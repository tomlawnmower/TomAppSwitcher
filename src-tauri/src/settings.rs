use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

fn default_theme() -> String {
    "dark".to_string()
}

fn default_hotkey_mode() -> String {
    "standard".to_string()
}

fn default_activation_behavior() -> String {
    "tap_toggle".to_string()
}

fn default_multi_window_behavior() -> String {
    "focus_recent".to_string()
}

fn default_position_mode() -> String {
    "active_monitor_center".to_string()
}

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MatchRule {
    #[serde(default, rename = "executableName")]
    pub executable_name: Option<String>,
    #[serde(default, rename = "appId")]
    pub app_id: Option<String>,
    #[serde(default, rename = "titlePattern")]
    pub title_pattern: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppEntry {
    pub row: usize,
    pub col: usize,
    pub name: String,
    #[serde(rename = "launchTarget", alias = "shortcutLocation")]
    pub launch_target: String,
    #[serde(default, rename = "arguments")]
    pub arguments: Option<String>,
    #[serde(default, rename = "imageLocation")]
    pub image_location: Option<String>,
    #[serde(default, rename = "quickKey")]
    pub quick_key: Option<String>,
    #[serde(default, rename = "matchRule")]
    pub match_rule: MatchRule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub rows: usize,
    pub columns: usize,
    #[serde(rename = "cellWidth")]
    pub cell_width: u32,
    #[serde(rename = "cellHeight")]
    pub cell_height: u32,
    pub modifier: String,
    pub key: String,
    #[serde(default = "default_hotkey_mode", rename = "hotkeyMode")]
    pub hotkey_mode: String,
    #[serde(default = "default_activation_behavior", rename = "activationBehavior")]
    pub activation_behavior: String,
    #[serde(default = "default_multi_window_behavior", rename = "multiWindowBehavior")]
    pub multi_window_behavior: String,
    #[serde(default = "default_true", rename = "showUnpinnedRunning")]
    pub show_unpinned_running: bool,
    #[serde(default = "default_true", rename = "framelessOverlay")]
    pub frameless_overlay: bool,
    #[serde(default = "default_true", rename = "autoHideOnBlur")]
    pub auto_hide_on_blur: bool,
    #[serde(default = "default_position_mode", rename = "positionMode")]
    pub position_mode: String,
    #[serde(default = "default_false", rename = "centerMouseOnStartup")]
    pub center_mouse_on_startup: bool,
    #[serde(default = "default_false", rename = "enableDebugLogging")]
    pub enable_debug_logging: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default, rename = "cellColor")]
    pub cell_color: Option<String>,
    #[serde(default, rename = "highlightColor")]
    pub highlight_color: Option<String>,
    #[serde(default, rename = "appList", alias = "shortcutList")]
    pub app_list: Vec<AppEntry>,
}

#[allow(dead_code)]
pub const DEFAULT_QUICK_KEYS: [[&str; 4]; 4] = [
    ["1", "2", "3", "4"],
    ["Q", "W", "E", "R"],
    ["A", "S", "D", "F"],
    ["Z", "X", "C", "V"],
];

#[allow(dead_code)]
pub fn default_quick_key_for_cell(row: usize, col: usize) -> Option<String> {
    if (1..=4).contains(&row) && (1..=4).contains(&col) {
        Some(DEFAULT_QUICK_KEYS[row - 1][col - 1].to_string())
    } else {
        None
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            rows: 4,
            columns: 4,
            cell_width: 156,
            cell_height: 48,
            modifier: "Alt".to_string(),
            key: "Space".to_string(),
            hotkey_mode: default_hotkey_mode(),
            activation_behavior: default_activation_behavior(),
            multi_window_behavior: default_multi_window_behavior(),
            show_unpinned_running: true,
            frameless_overlay: true,
            auto_hide_on_blur: true,
            position_mode: default_position_mode(),
            center_mouse_on_startup: false,
            enable_debug_logging: false,
            theme: default_theme(),
            cell_color: None,
            highlight_color: None,
            app_list: Vec::new(),
        }
    }
}

pub fn get_settings_dir() -> PathBuf {
    let mut dir = platform_config_root();
    dir.push("TomAppSwitcher");
    dir
}

pub fn get_settings_file_path() -> PathBuf {
    let mut path = get_settings_dir();
    path.push("settings.json");
    path
}

fn platform_config_root() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            let mut path = PathBuf::from(home);
            path.push("Library");
            path.push("Application Support");
            return path;
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg);
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            let mut path = PathBuf::from(home);
            path.push(".config");
            return path;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn normalize_quick_key(raw: Option<&str>) -> Option<String> {
    raw.and_then(|s| {
        let trimmed = s.trim().to_uppercase();
        let ch = trimmed.chars().next()?;
        if ch.is_ascii_alphanumeric() {
            Some(ch.to_string())
        } else {
            None
        }
    })
}

pub fn clamp_settings(settings: &mut Settings) {
    settings.rows = settings.rows.clamp(1, 20);
    settings.columns = settings.columns.clamp(1, 20);
    settings.cell_width = settings.cell_width.clamp(80, 400);
    settings.cell_height = settings.cell_height.clamp(32, 150);

    if !matches!(settings.hotkey_mode.as_str(), "standard" | "override_alt_tab") {
        settings.hotkey_mode = default_hotkey_mode();
    }
    if !matches!(settings.activation_behavior.as_str(), "tap_toggle" | "hold_release") {
        settings.activation_behavior = default_activation_behavior();
    }
    if !matches!(
        settings.multi_window_behavior.as_str(),
        "focus_recent" | "cycle" | "show_picker"
    ) {
        settings.multi_window_behavior = default_multi_window_behavior();
    }
    if !matches!(
        settings.position_mode.as_str(),
        "active_monitor_center" | "primary_center" | "cursor_monitor" | "remember_position"
    ) {
        settings.position_mode = default_position_mode();
    }

    for entry in &mut settings.app_list {
        entry.quick_key = normalize_quick_key(entry.quick_key.as_deref());
    }
}

pub fn load_settings() -> Settings {
    let path = get_settings_file_path();
    if path.exists() {
        match fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str::<Settings>(&content) {
                Ok(mut settings) => {
                    clamp_settings(&mut settings);
                    return settings;
                }
                Err(e) => eprintln!(
                    "[Settings] Failed to parse settings.json: {}. Using defaults.",
                    e
                ),
            },
            Err(e) => eprintln!(
                "[Settings] Failed to read settings.json: {}. Using defaults.",
                e
            ),
        }
    }

    let default_settings = Settings::default();
    let _ = save_settings(&default_settings);
    default_settings
}

pub fn save_settings(settings: &Settings) -> Result<(), String> {
    let mut clean_settings = settings.clone();
    clamp_settings(&mut clean_settings);
    let dir = get_settings_dir();
    if !dir.exists() {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    let path = get_settings_file_path();
    let json = serde_json::to_string_pretty(&clean_settings).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_settings() {
        let s = Settings::default();
        assert_eq!(s.rows, 4);
        assert_eq!(s.columns, 4);
        assert_eq!(s.cell_width, 156);
        assert_eq!(s.cell_height, 48);
        assert_eq!(s.modifier, "Alt");
        assert_eq!(s.key, "Space");
        assert_eq!(s.hotkey_mode, "standard");
        assert_eq!(s.activation_behavior, "tap_toggle");
        assert_eq!(s.multi_window_behavior, "focus_recent");
        assert!(s.show_unpinned_running);
        assert!(s.frameless_overlay);
        assert!(s.auto_hide_on_blur);
        assert_eq!(s.theme, "dark");
        assert!(s.app_list.is_empty());
    }

    #[test]
    fn test_default_quick_keys_grid() {
        let expected = [
            ["1", "2", "3", "4"],
            ["Q", "W", "E", "R"],
            ["A", "S", "D", "F"],
            ["Z", "X", "C", "V"],
        ];
        for (r_idx, row) in expected.iter().enumerate() {
            for (c_idx, &key) in row.iter().enumerate() {
                assert_eq!(
                    default_quick_key_for_cell(r_idx + 1, c_idx + 1),
                    Some(key.to_string())
                );
            }
        }
        assert_eq!(default_quick_key_for_cell(0, 1), None);
        assert_eq!(default_quick_key_for_cell(5, 1), None);
        assert_eq!(default_quick_key_for_cell(1, 5), None);
    }

    #[test]
    fn test_json_serialization_and_aliases() {
        let legacy_json = r#"{
            "rows": 3,
            "columns": 4,
            "cellWidth": 140,
            "cellHeight": 42,
            "modifier": "Alt+Shift",
            "key": "Z",
            "shortcutList": [
                {
                    "row": 1,
                    "col": 2,
                    "name": "VS Code",
                    "shortcutLocation": "C:\\Apps\\Code.exe",
                    "arguments": "--new-window",
                    "quickKey": "v"
                }
            ]
        }"#;

        let mut parsed: Settings = serde_json::from_str(legacy_json).expect("Deserialization failed");
        clamp_settings(&mut parsed);

        assert_eq!(parsed.rows, 3);
        assert_eq!(parsed.columns, 4);
        assert!(parsed.show_unpinned_running);
        assert!(parsed.frameless_overlay);
        assert_eq!(parsed.app_list.len(), 1);
        assert_eq!(parsed.app_list[0].launch_target, "C:\\Apps\\Code.exe");
        assert_eq!(parsed.app_list[0].quick_key, Some("V".to_string()));
    }

    #[test]
    fn test_clamp_settings_and_invalid_enums() {
        let mut s = Settings {
            rows: 99,
            columns: 0,
            cell_width: 10,
            cell_height: 500,
            hotkey_mode: "bogus".to_string(),
            activation_behavior: "bogus".to_string(),
            multi_window_behavior: "bogus".to_string(),
            position_mode: "bogus".to_string(),
            ..Default::default()
        };
        clamp_settings(&mut s);
        assert_eq!(s.rows, 20);
        assert_eq!(s.columns, 1);
        assert_eq!(s.cell_width, 80);
        assert_eq!(s.cell_height, 150);
        assert_eq!(s.hotkey_mode, "standard");
        assert_eq!(s.activation_behavior, "tap_toggle");
        assert_eq!(s.multi_window_behavior, "focus_recent");
        assert_eq!(s.position_mode, "active_monitor_center");
    }

    #[test]
    fn test_normalize_quick_key() {
        assert_eq!(normalize_quick_key(Some("  a ")), Some("A".to_string()));
        assert_eq!(normalize_quick_key(Some("12")), Some("1".to_string()));
        assert_eq!(normalize_quick_key(Some(" ")), None);
        assert_eq!(normalize_quick_key(Some("!")), None);
        assert_eq!(normalize_quick_key(None), None);
    }
}
