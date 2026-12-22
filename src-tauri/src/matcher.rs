use crate::platform::RunningWindow;
use crate::settings::AppEntry;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CellMatchState {
    pub row: usize,
    pub col: usize,
    #[serde(rename = "isRunning")]
    pub is_running: bool,
    #[serde(rename = "isFocused")]
    pub is_focused: bool,
    #[serde(rename = "windowCount")]
    pub window_count: usize,
    pub windows: Vec<RunningWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SwitcherSnapshot {
    pub cells: Vec<CellMatchState>,
    #[serde(rename = "unpinnedWindows")]
    pub unpinned_windows: Vec<RunningWindow>,
    #[serde(rename = "totalRunningWindows")]
    pub total_running_windows: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SwitchDecision {
    FocusWindow(RunningWindow),
    ShowWindowPicker(Vec<RunningWindow>),
    LaunchApp,
}

fn normalize_path_for_compare(path: &str) -> String {
    let trimmed = path.trim().trim_matches('"').replace('\\', "/");
    let stripped = trimmed.trim_end_matches('/');
    stripped.to_lowercase()
}

pub fn extract_executable_stem(raw: &str) -> String {
    let normalized = raw.trim().trim_matches('"').replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    let base = trimmed.rsplit('/').next().unwrap_or(trimmed);
    let lower = base.to_lowercase();
    for suffix in [".exe", ".app", ".lnk", ".desktop", ".bat", ".cmd"] {
        if let Some(stripped) = lower.strip_suffix(suffix) {
            if !stripped.is_empty() {
                return stripped.to_string();
            }
        }
    }
    lower
}

pub fn title_matches_pattern(title: &str, pattern: &str) -> bool {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return true;
    }

    // Regex syntax: /pattern/
    if trimmed.len() >= 2 && trimmed.starts_with('/') && trimmed.ends_with('/') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if let Ok(re) = RegexBuilder::new(inner).case_insensitive(true).build() {
            return re.is_match(title);
        }
    }

    title.to_lowercase().contains(&trimmed.to_lowercase())
}

pub fn window_matches_entry(win: &RunningWindow, entry: &AppEntry) -> bool {
    // 1. If a title pattern is configured, it MUST match first.
    if let Some(ref pattern) = entry.match_rule.title_pattern {
        if !pattern.trim().is_empty() && !title_matches_pattern(&win.title, pattern) {
            return false;
        }
    }

    // 2. Match by App ID (macOS bundle ID, Linux WM_CLASS / desktop ID, Windows AUMID)
    if let Some(ref rule_app_id) = entry.match_rule.app_id {
        let rule_id_norm = rule_app_id.trim().to_lowercase();
        if !rule_id_norm.is_empty() {
            if let Some(ref win_app_id) = win.app_id {
                let win_id_norm = win_app_id.trim().to_lowercase();
                if win_id_norm == rule_id_norm
                    || win_id_norm.ends_with(&format!(".{}", rule_id_norm))
                    || rule_id_norm.ends_with(&format!(".{}", win_id_norm))
                {
                    return true;
                }
            }
        }
    }

    // 3. Match by canonical executable path (including macOS .app bundle prefix)
    let launch_norm = normalize_path_for_compare(&entry.launch_target);
    if !launch_norm.is_empty() {
        if let Some(ref win_exe) = win.executable_path {
            let win_exe_norm = normalize_path_for_compare(win_exe);
            if !win_exe_norm.is_empty() {
                if win_exe_norm == launch_norm {
                    return true;
                }
                // macOS .app bundle match: /Applications/Code.app matches /Applications/Code.app/Contents/MacOS/Electron
                if launch_norm.ends_with(".app")
                    && win_exe_norm.starts_with(&format!("{}/", launch_norm))
                {
                    return true;
                }
            }
        }
    }

    // 4. Match by configured executable_name (or derived from launch_target)
    let target_stem = entry
        .match_rule
        .executable_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(extract_executable_stem)
        .unwrap_or_else(|| extract_executable_stem(&entry.launch_target));

    if !target_stem.is_empty() {
        if let Some(ref win_exe) = win.executable_path {
            let win_stem = extract_executable_stem(win_exe);
            if !win_stem.is_empty() && win_stem == target_stem {
                return true;
            }
        }
        let win_app_stem = extract_executable_stem(&win.app_name);
        if !win_app_stem.is_empty() && win_app_stem == target_stem {
            return true;
        }
    }

    // 5. Fallback: if title pattern was explicitly specified AND no executable/appId was set, match by title alone
    let has_identity = !launch_norm.is_empty()
        || entry
            .match_rule
            .executable_name
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
        || entry
            .match_rule
            .app_id
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);

    if !has_identity {
        if let Some(ref pattern) = entry.match_rule.title_pattern {
            if !pattern.trim().is_empty() {
                return title_matches_pattern(&win.title, pattern);
            }
        }
    }

    false
}

pub fn build_snapshot(entries: &[AppEntry], running_windows: &[RunningWindow]) -> SwitcherSnapshot {
    let mut matched_window_ids: HashSet<String> = HashSet::new();
    let mut cells = Vec::with_capacity(entries.len());

    for entry in entries {
        let mut matched: Vec<RunningWindow> = Vec::new();
        for win in running_windows {
            if window_matches_entry(win, entry) {
                matched_window_ids.insert(win.window_id.clone());
                matched.push(win.clone());
            }
        }

        let is_focused = matched.iter().any(|w| w.is_focused);
        cells.push(CellMatchState {
            row: entry.row,
            col: entry.col,
            is_running: !matched.is_empty(),
            is_focused,
            window_count: matched.len(),
            windows: matched,
        });
    }

    let unpinned_windows: Vec<RunningWindow> = running_windows
        .iter()
        .filter(|w| !matched_window_ids.contains(&w.window_id))
        .cloned()
        .collect();

    SwitcherSnapshot {
        cells,
        unpinned_windows,
        total_running_windows: running_windows.len(),
    }
}

pub fn decide_switch_action(
    matches: &[RunningWindow],
    multi_window_behavior: &str,
    last_cycled_window_id: Option<&str>,
) -> SwitchDecision {
    match matches.len() {
        0 => SwitchDecision::LaunchApp,
        1 => SwitchDecision::FocusWindow(matches[0].clone()),
        _ => match multi_window_behavior {
            "show_picker" => SwitchDecision::ShowWindowPicker(matches.to_vec()),
            "cycle" => {
                let current_idx = matches
                    .iter()
                    .position(|w| w.is_focused)
                    .or_else(|| {
                        last_cycled_window_id
                            .and_then(|id| matches.iter().position(|w| w.window_id == id))
                    });
                let next_idx = match current_idx {
                    Some(idx) => (idx + 1) % matches.len(),
                    None => 0,
                };
                SwitchDecision::FocusWindow(matches[next_idx].clone())
            }
            _ => {
                // focus_recent: pick MRU (index 0), or cycle to index 1 if index 0 was already focused
                if matches[0].is_focused {
                    SwitchDecision::FocusWindow(matches[1].clone())
                } else {
                    SwitchDecision::FocusWindow(matches[0].clone())
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::MatchRule;

    fn mock_window(
        id: &str,
        title: &str,
        app_name: &str,
        exe: Option<&str>,
        app_id: Option<&str>,
        focused: bool,
    ) -> RunningWindow {
        RunningWindow {
            window_id: id.to_string(),
            pid: 1000,
            title: title.to_string(),
            app_name: app_name.to_string(),
            executable_path: exe.map(|s| s.to_string()),
            app_id: app_id.map(|s| s.to_string()),
            is_minimized: false,
            is_focused: focused,
            workspace: None,
        }
    }

    fn mock_entry(row: usize, col: usize, name: &str, target: &str, rule: MatchRule) -> AppEntry {
        AppEntry {
            row,
            col,
            name: name.to_string(),
            launch_target: target.to_string(),
            arguments: None,
            image_location: None,
            quick_key: None,
            match_rule: rule,
        }
    }

    #[test]
    fn test_match_by_executable_path_case_insensitive() {
        let win = mock_window(
            "w1",
            "main.rs - VS Code",
            "Code",
            Some("C:\\Program Files\\Microsoft VS Code\\Code.exe"),
            None,
            false,
        );
        let entry = mock_entry(
            1,
            1,
            "VS Code",
            "c:/program files/microsoft vs code/code.exe",
            MatchRule::default(),
        );
        assert!(window_matches_entry(&win, &entry));
    }

    #[test]
    fn test_match_macos_app_bundle_prefix() {
        let win = mock_window(
            "w2",
            "Safari",
            "Safari",
            Some("/Applications/Safari.app/Contents/MacOS/Safari"),
            Some("com.apple.Safari"),
            false,
        );
        let entry = mock_entry(
            1,
            2,
            "Safari",
            "/Applications/Safari.app",
            MatchRule::default(),
        );
        assert!(window_matches_entry(&win, &entry));
    }

    #[test]
    fn test_match_by_app_id_and_title_disambiguation() {
        let work_chrome = mock_window(
            "w1",
            "Gmail - Work - Google Chrome",
            "Google Chrome",
            Some("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"),
            Some("chrome"),
            false,
        );
        let personal_chrome = mock_window(
            "w2",
            "YouTube - Personal - Google Chrome",
            "Google Chrome",
            Some("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"),
            Some("chrome"),
            true,
        );

        let work_entry = mock_entry(
            1,
            1,
            "Chrome Work",
            "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
            MatchRule {
                executable_name: Some("chrome.exe".to_string()),
                app_id: Some("chrome".to_string()),
                title_pattern: Some("Work".to_string()),
            },
        );
        let personal_entry = mock_entry(
            1,
            2,
            "Chrome Personal",
            "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
            MatchRule {
                executable_name: Some("chrome.exe".to_string()),
                app_id: Some("chrome".to_string()),
                title_pattern: Some("/personal|youtube/".to_string()),
            },
        );

        assert!(window_matches_entry(&work_chrome, &work_entry));
        assert!(!window_matches_entry(&personal_chrome, &work_entry));
        assert!(window_matches_entry(&personal_chrome, &personal_entry));
        assert!(!window_matches_entry(&work_chrome, &personal_entry));
    }

    #[test]
    fn test_build_snapshot_separates_pinned_and_unpinned() {
        let entries = vec![mock_entry(
            1,
            1,
            "VS Code",
            "C:\\Apps\\Code.exe",
            MatchRule::default(),
        )];
        let windows = vec![
            mock_window("w1", "Code", "Code", Some("C:\\Apps\\Code.exe"), None, true),
            mock_window("w2", "Spotify", "Spotify", Some("C:\\Apps\\Spotify.exe"), None, false),
        ];

        let snap = build_snapshot(&entries, &windows);
        assert_eq!(snap.total_running_windows, 2);
        assert_eq!(snap.cells.len(), 1);
        assert!(snap.cells[0].is_running);
        assert!(snap.cells[0].is_focused);
        assert_eq!(snap.cells[0].window_count, 1);
        assert_eq!(snap.unpinned_windows.len(), 1);
        assert_eq!(snap.unpinned_windows[0].window_id, "w2");
    }

    #[test]
    fn test_decide_switch_action_modes() {
        let w1 = mock_window("w1", "Win 1", "App", None, None, true);
        let w2 = mock_window("w2", "Win 2", "App", None, None, false);
        let w3 = mock_window("w3", "Win 3", "App", None, None, false);

        // 0 matches -> Launch
        assert_eq!(decide_switch_action(&[], "focus_recent", None), SwitchDecision::LaunchApp);

        // 1 match -> Focus
        assert_eq!(
            decide_switch_action(&[w2.clone()], "focus_recent", None),
            SwitchDecision::FocusWindow(w2.clone())
        );

        // >1 matches, focus_recent when first is already focused -> picks second
        assert_eq!(
            decide_switch_action(&[w1.clone(), w2.clone(), w3.clone()], "focus_recent", None),
            SwitchDecision::FocusWindow(w2.clone())
        );

        // >1 matches, cycle with last_cycled_id -> advances modulo len
        assert_eq!(
            decide_switch_action(&[w2.clone(), w3.clone()], "cycle", Some("w2")),
            SwitchDecision::FocusWindow(w3.clone())
        );

        // >1 matches, show_picker -> returns all matches
        assert_eq!(
            decide_switch_action(&[w1.clone(), w2.clone()], "show_picker", None),
            SwitchDecision::ShowWindowPicker(vec![w1, w2])
        );
    }
}
