use serde::{Deserialize, Serialize};

#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
pub mod linux;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RunningWindow {
    #[serde(rename = "windowId")]
    pub window_id: String,
    pub pid: u32,
    pub title: String,
    #[serde(rename = "appName")]
    pub app_name: String,
    #[serde(default, rename = "executablePath")]
    pub executable_path: Option<String>,
    #[serde(default, rename = "appId")]
    pub app_id: Option<String>,
    #[serde(default, rename = "isMinimized")]
    pub is_minimized: bool,
    #[serde(default, rename = "isFocused")]
    pub is_focused: bool,
    #[serde(default)]
    pub workspace: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResolvedApp {
    #[serde(rename = "targetPath")]
    pub target_path: String,
    pub arguments: Option<String>,
    pub name: Option<String>,
    #[serde(rename = "iconPath")]
    pub icon_path: Option<String>,
    #[serde(rename = "executableName")]
    pub executable_name: Option<String>,
    #[serde(rename = "appId")]
    pub app_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformStatus {
    pub os: String,
    pub session: String,
    #[serde(rename = "supportsWindowEnumeration")]
    pub supports_window_enumeration: bool,
    #[serde(rename = "supportsWindowFocus")]
    pub supports_window_focus: bool,
    #[serde(rename = "supportsAltTabHook")]
    pub supports_alt_tab_hook: bool,
    #[serde(rename = "accessibilityGranted")]
    pub accessibility_granted: bool,
    pub notes: Option<String>,
}

pub trait PlatformBackend: Send + Sync {
    fn list_running_windows(&self) -> Result<Vec<RunningWindow>, String>;
    fn focus_window(&self, window_id: &str) -> Result<(), String>;
    fn close_window(&self, window_id: &str) -> Result<(), String>;
    fn launch_app(&self, target: &str, arguments: Option<&str>) -> Result<(), String>;
    fn extract_icon(&self, path: &str) -> Result<String, String>;
    fn resolve_item(&self, raw_path: &str) -> ResolvedApp;
    fn center_mouse_cursor(&self);
    fn status(&self) -> PlatformStatus;
}

pub fn get_backend() -> Box<dyn PlatformBackend> {
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsBackend)
    }
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacOsBackend)
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Box::new(linux::LinuxBackend)
    }
}

pub fn create_fallback_icon(file_path: &str) -> String {
    use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
    let is_dir = !file_path.trim().is_empty() && std::path::Path::new(file_path).is_dir();
    let svg = if is_dir {
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#3b82f6" width="32" height="32"><path d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z"/></svg>"##
    } else {
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#6366f1" width="32" height="32"><rect x="3" y="4" width="18" height="16" rx="3" fill="#6366f1"/><rect x="5" y="8" width="14" height="10" rx="1.5" fill="#e0e7ff"/><circle cx="6.5" cy="6" r="0.8" fill="#ffffff"/><circle cx="9" cy="6" r="0.8" fill="#ffffff"/></svg>"##
    };
    format!("data:image/svg+xml;base64,{}", BASE64.encode(svg.as_bytes()))
}

pub fn normalize_launch_path(path: &str) -> String {
    let mut clean_path = path.trim().trim_matches('"').to_string();
    #[cfg(target_os = "windows")]
    {
        if clean_path.contains('/')
            && !clean_path.starts_with("http://")
            && !clean_path.starts_with("https://")
        {
            clean_path = clean_path.replace('/', "\\");
        }
    }
    clean_path
}

pub fn split_path_and_args(raw_path: &str, raw_args: Option<&str>) -> (String, Option<String>) {
    let trimmed_path = raw_path.trim();
    let trimmed_args = raw_args.map(|a| a.trim()).filter(|a| !a.is_empty());

    if let Some(args) = trimmed_args {
        let clean_target = normalize_launch_path(trimmed_path);
        return (clean_target, Some(args.to_string()));
    }

    if trimmed_path.is_empty() {
        return (String::new(), None);
    }

    if trimmed_path.starts_with("http://") || trimmed_path.starts_with("https://") {
        return (trimmed_path.to_string(), None);
    }

    let clean_path = normalize_launch_path(trimmed_path);
    if std::path::Path::new(&clean_path).exists() {
        return (clean_path, None);
    }

    if trimmed_path.starts_with('"') {
        if let Some(end_quote_idx) = trimmed_path[1..].find('"') {
            let target = &trimmed_path[1..end_quote_idx + 1];
            let rest = trimmed_path[end_quote_idx + 2..].trim();
            let args = if rest.is_empty() {
                None
            } else {
                Some(rest.to_string())
            };
            return (normalize_launch_path(target), args);
        }
    }

    let lower = trimmed_path.to_lowercase();
    let exts = [".exe", ".bat", ".cmd", ".com", ".lnk", ".ps1", ".vbs", ".app", ".desktop"];
    for ext in exts {
        if let Some(idx) = lower.find(ext) {
            let split_pos = idx + ext.len();
            let after = &trimmed_path[split_pos..];
            if after.is_empty() || after.starts_with(' ') || after.starts_with('\t') {
                let target = &trimmed_path[..split_pos];
                let rest = after.trim();
                let args = if rest.is_empty() {
                    None
                } else {
                    Some(rest.to_string())
                };
                return (normalize_launch_path(target), args);
            }
        }
    }

    (clean_path, None)
}
