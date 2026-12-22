use crate::matcher::{build_snapshot, decide_switch_action, SwitchDecision, SwitcherSnapshot};
use crate::platform::{self, PlatformStatus, ResolvedApp, RunningWindow};
use crate::settings::{self, Settings};
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::Ordering;
use tauri::Manager;

pub fn should_log(enable_debug_logging: bool) -> bool {
    enable_debug_logging
}

pub fn log_to_file(msg: &str) {
    let settings = settings::load_settings();
    if !should_log(settings.enable_debug_logging) {
        return;
    }
    let mut log_path = settings::get_settings_dir();
    log_path.push("debug.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let timestamp = unix_timestamp();
        let _ = writeln!(file, "[{}] {}", timestamp, msg);
    }
}

fn unix_timestamp() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Debug, PartialEq)]
pub enum WindowCloseAction {
    HideToSystemTray,
    DefaultClose,
}

pub fn determine_window_close_action(is_close_requested_event: bool) -> WindowCloseAction {
    if is_close_requested_event {
        WindowCloseAction::HideToSystemTray
    } else {
        WindowCloseAction::DefaultClose
    }
}

pub fn should_toggle_show(is_visible: bool, is_focused: bool) -> bool {
    !is_visible || !is_focused
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowGridDimensions {
    pub required_width: f64,
    pub required_height: f64,
    pub max_width: f64,
    pub max_height: f64,
    pub min_width: f64,
    pub min_height: f64,
}

pub const HEADER_HEIGHT: usize = 44;
pub const FOOTER_HEIGHT: usize = 26;
pub const UNPINNED_BAR_HEIGHT: usize = 198;
pub const GRID_GAP: usize = 4;
pub const GRID_PAD_X: usize = 16;
pub const GRID_PAD_Y: usize = 16;
pub const CONTAINER_BORDER: usize = 2;
pub const DPI_SAFETY_BUFFER: usize = 6;

pub fn calculate_switcher_window_dimensions(
    rows: usize,
    columns: usize,
    cell_width: u32,
    cell_height: u32,
    show_unpinned_bar: bool,
) -> WindowGridDimensions {
    let grid_width = (columns * cell_width as usize) + (columns.saturating_sub(1) * GRID_GAP);
    let grid_height = (rows * cell_height as usize) + (rows.saturating_sub(1) * GRID_GAP);

    let unpinned_h = if show_unpinned_bar {
        UNPINNED_BAR_HEIGHT
    } else {
        0
    };

    let required_width =
        (grid_width + GRID_PAD_X + CONTAINER_BORDER + DPI_SAFETY_BUFFER).max(420) as f64;
    let required_height = (grid_height
        + HEADER_HEIGHT
        + FOOTER_HEIGHT
        + GRID_PAD_Y
        + CONTAINER_BORDER
        + DPI_SAFETY_BUFFER
        + unpinned_h) as f64;

    let min_w = 320.0f64.min(required_width);
    let min_h = 180.0f64.min(required_height);

    WindowGridDimensions {
        required_width,
        required_height,
        max_width: required_width,
        max_height: required_height,
        min_width: min_w,
        min_height: min_h,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwitchActionResult {
    pub action: String, // "focused" | "launched" | "pick_window" | "noop"
    pub windows: Vec<RunningWindow>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveSettingsResult {
    #[serde(rename = "hotkeyRegistered")]
    pub hotkey_registered: bool,
    #[serde(rename = "hotkeyError")]
    pub hotkey_error: Option<String>,
    #[serde(rename = "activeModifier")]
    pub active_modifier: String,
    #[serde(rename = "activeKey")]
    pub active_key: String,
}

#[tauri::command]
pub fn get_settings() -> Settings {
    log_to_file("[IPC] get_settings requested");
    settings::load_settings()
}

#[tauri::command]
pub fn save_settings(
    app: tauri::AppHandle,
    mut settings: Settings,
) -> Result<SaveSettingsResult, String> {
    log_to_file(&format!(
        "[IPC] save_settings: {} apps",
        settings.app_list.len()
    ));

    let previous = settings::load_settings();
    let hotkey_res = crate::hotkey::register_hotkey(&app, &settings.modifier, &settings.key);

    let (hotkey_registered, hotkey_error) = match hotkey_res {
        Ok(_) => (true, None),
        Err(err) => {
            // Revert hotkey fields to previous working shortcut so the user isn't left without one
            settings.modifier = previous.modifier;
            settings.key = previous.key;
            let _ = crate::hotkey::register_hotkey(&app, &settings.modifier, &settings.key);
            (false, Some(err))
        }
    };

    settings::save_settings(&settings)?;

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_decorations(!settings.frameless_overlay);
        let _ = window.set_always_on_top(true);
        let _ = window.set_skip_taskbar(settings.frameless_overlay);
    }

    Ok(SaveSettingsResult {
        hotkey_registered,
        hotkey_error,
        active_modifier: settings.modifier,
        active_key: settings.key,
    })
}

#[tauri::command]
pub fn suspend_hotkey(app: tauri::AppHandle) {
    crate::hotkey::suspend_hotkey(&app);
}

#[tauri::command]
pub fn resume_hotkey(app: tauri::AppHandle) -> Result<(), String> {
    let settings = settings::load_settings();
    crate::hotkey::register_hotkey(&app, &settings.modifier, &settings.key).map(|_| ())
}

#[tauri::command]
pub fn get_switcher_snapshot(state: tauri::State<'_, AppState>) -> Result<SwitcherSnapshot, String> {
    let settings = settings::load_settings();
    let backend = platform::get_backend();
    let windows = match backend.list_running_windows() {
        Ok(wins) => wins,
        Err(e) => {
            let msg = format!("[list_running_windows] Error: {}", e);
            eprintln!("{}", msg);
            log_to_file(&msg);
            Vec::new()
        }
    };
    let snapshot = build_snapshot(&settings.app_list, &windows);
    let has_unpinned = settings.show_unpinned_running && !snapshot.unpinned_windows.is_empty();
    state
        .has_unpinned_bar
        .store(has_unpinned, Ordering::Relaxed);
    Ok(snapshot)
}

#[tauri::command]
pub fn get_running_windows() -> Result<Vec<RunningWindow>, String> {
    let backend = platform::get_backend();
    backend.list_running_windows()
}

#[tauri::command]
pub fn switch_or_launch(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    row: usize,
    col: usize,
    force_launch: Option<bool>,
) -> Result<SwitchActionResult, String> {
    let settings = settings::load_settings();
    let Some(entry) = settings
        .app_list
        .iter()
        .find(|e| e.row == row && e.col == col)
    else {
        return Ok(SwitchActionResult {
            action: "noop".to_string(),
            windows: Vec::new(),
            message: Some("No app configured in this cell".to_string()),
        });
    };

    let backend = platform::get_backend();

    if force_launch.unwrap_or(false) {
        backend.launch_app(&entry.launch_target, entry.arguments.as_deref())?;
        let _ = window.hide();
        return Ok(SwitchActionResult {
            action: "launched".to_string(),
            windows: Vec::new(),
            message: Some(format!("Launched {}", entry.name)),
        });
    }

    let running = match backend.list_running_windows() {
        Ok(wins) => wins,
        Err(e) => {
            let msg = format!("[switch_or_launch] list_running_windows error: {}", e);
            eprintln!("{}", msg);
            log_to_file(&msg);
            Vec::new()
        }
    };
    let snapshot = build_snapshot(std::slice::from_ref(entry), &running);
    let matches = snapshot
        .cells
        .into_iter()
        .next()
        .map(|c| c.windows)
        .unwrap_or_default();

    let last_cycled = state
        .last_cycled_window
        .lock()
        .ok()
        .and_then(|g| g.clone());

    match decide_switch_action(
        &matches,
        &settings.multi_window_behavior,
        last_cycled.as_deref(),
    ) {
        SwitchDecision::FocusWindow(target_win) => {
            if let Ok(mut guard) = state.last_cycled_window.lock() {
                *guard = Some(target_win.window_id.clone());
            }
            let _ = window.hide();
            backend.focus_window(&target_win.window_id)?;
            Ok(SwitchActionResult {
                action: "focused".to_string(),
                windows: vec![target_win],
                message: Some(format!("Switched to {}", entry.name)),
            })
        }
        SwitchDecision::ShowWindowPicker(wins) => Ok(SwitchActionResult {
            action: "pick_window".to_string(),
            windows: wins,
            message: None,
        }),
        SwitchDecision::LaunchApp => {
            backend.launch_app(&entry.launch_target, entry.arguments.as_deref())?;
            let _ = window.hide();
            Ok(SwitchActionResult {
                action: "launched".to_string(),
                windows: Vec::new(),
                message: Some(format!("Launched {}", entry.name)),
            })
        }
    }
}

#[tauri::command]
pub fn focus_window(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    window_id: String,
) -> Result<(), String> {
    if let Ok(mut guard) = state.last_cycled_window.lock() {
        *guard = Some(window_id.clone());
    }
    let _ = window.hide();
    let backend = platform::get_backend();
    backend.focus_window(&window_id)
}

#[tauri::command]
pub fn close_running_window(window_id: String) -> Result<(), String> {
    let backend = platform::get_backend();
    backend.close_window(&window_id)
}

#[tauri::command]
pub fn launch_app(
    window: tauri::WebviewWindow,
    path: String,
    arguments: Option<String>,
) -> Result<(), String> {
    let backend = platform::get_backend();
    backend.launch_app(&path, arguments.as_deref())?;
    let _ = window.hide();
    Ok(())
}

#[tauri::command]
pub fn set_ui_state(
    state: tauri::State<'_, AppState>,
    edit_mode: bool,
    modal_open: bool,
) -> Result<(), String> {
    state.is_edit_mode.store(edit_mode, Ordering::Relaxed);
    state.is_modal_open.store(modal_open, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn resize_window_to_grid(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    rows: usize,
    columns: usize,
    cell_width: u32,
    cell_height: u32,
    show_unpinned_bar: Option<bool>,
) -> Result<(), String> {
    let unpinned = show_unpinned_bar
        .unwrap_or_else(|| state.has_unpinned_bar.load(Ordering::Relaxed));
    state.has_unpinned_bar.store(unpinned, Ordering::Relaxed);
    resize_window_to_grid_internal(&window, rows, columns, cell_width, cell_height, unpinned)
}

pub fn resize_window_to_grid_internal(
    window: &tauri::WebviewWindow,
    rows: usize,
    columns: usize,
    cell_width: u32,
    cell_height: u32,
    show_unpinned_bar: bool,
) -> Result<(), String> {
    let dims = calculate_switcher_window_dimensions(
        rows,
        columns,
        cell_width,
        cell_height,
        show_unpinned_bar,
    );

    let max_size = tauri::Size::Logical(tauri::LogicalSize {
        width: dims.max_width,
        height: dims.max_height,
    });
    let min_size = tauri::Size::Logical(tauri::LogicalSize {
        width: dims.min_width,
        height: dims.min_height,
    });
    let target_size = tauri::Size::Logical(tauri::LogicalSize {
        width: dims.required_width,
        height: dims.required_height,
    });

    let _ = window.unmaximize();
    let _ = window.set_max_size(None::<tauri::Size>);
    let _ = window.set_min_size(Some(min_size));
    let _ = window.set_max_size(Some(max_size));
    let _ = window.set_size(target_size);

    Ok(())
}

#[tauri::command]
pub fn extract_icon(path: String) -> Result<String, String> {
    let (target, _) = platform::split_path_and_args(&path, None);
    let backend = platform::get_backend();
    backend.extract_icon(&target)
}

#[tauri::command]
pub fn resolve_item(path: String) -> ResolvedApp {
    let backend = platform::get_backend();
    backend.resolve_item(&path)
}

#[tauri::command]
pub fn pick_file(state: tauri::State<'_, AppState>) -> Option<String> {
    let prev = state.is_modal_open.swap(true, Ordering::Relaxed);
    let res = rfd::FileDialog::new()
        .set_title("Select Application, Shortcut, or File")
        .pick_file()
        .map(|p| p.to_string_lossy().to_string());
    state.is_modal_open.store(prev, Ordering::Relaxed);
    res
}

#[tauri::command]
pub fn pick_image(state: tauri::State<'_, AppState>) -> Option<String> {
    let prev = state.is_modal_open.swap(true, Ordering::Relaxed);
    let res = rfd::FileDialog::new()
        .set_title("Select Custom Icon Image")
        .add_filter("Image Files", &["png", "jpg", "jpeg", "ico", "bmp", "svg", "webp"])
        .pick_file()
        .map(|p| p.to_string_lossy().to_string());
    state.is_modal_open.store(prev, Ordering::Relaxed);
    res
}

#[tauri::command]
pub fn center_cursor(window: tauri::WebviewWindow) -> Result<(), String> {
    let _ = window.center();
    let backend = platform::get_backend();
    backend.center_mouse_cursor();
    Ok(())
}

#[tauri::command]
pub fn hide_window(window: tauri::WebviewWindow) -> Result<(), String> {
    log_to_file("[IPC] hide_window requested");
    let _ = window.hide();
    Ok(())
}

#[tauri::command]
pub fn get_settings_path() -> String {
    settings::get_settings_file_path()
        .to_string_lossy()
        .to_string()
}

#[tauri::command]
pub fn open_settings_folder() -> Result<(), String> {
    let dir = settings::get_settings_dir();
    if !dir.exists() {
        let _ = std::fs::create_dir_all(&dir);
    }
    open::that(&dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_platform_status() -> PlatformStatus {
    platform::get_backend().status()
}

#[tauri::command]
pub fn exit_app(app: tauri::AppHandle) {
    log_to_file("[IPC] exit_app requested");
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.destroy();
    }
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_window_close_requested_interception() {
        assert_eq!(
            determine_window_close_action(true),
            WindowCloseAction::HideToSystemTray
        );
        assert_eq!(
            determine_window_close_action(false),
            WindowCloseAction::DefaultClose
        );
    }

    #[test]
    fn test_should_toggle_show() {
        assert!(should_toggle_show(false, false));
        assert!(should_toggle_show(true, false));
        assert!(!should_toggle_show(true, true));
    }

    #[test]
    fn test_calculate_switcher_window_dimensions() {
        let without_bar = calculate_switcher_window_dimensions(4, 5, 156, 48, false);
        let with_bar = calculate_switcher_window_dimensions(4, 5, 156, 48, true);

        // grid_w = 5*156 + 4*4 = 796; +16 pad +2 border +6 buffer = 820
        assert_eq!(without_bar.required_width, 820.0);
        // grid_h = 4*48 + 3*4 = 204; +44 +26 +16 pad +2 border +6 buffer = 298
        assert_eq!(without_bar.required_height, 298.0);
        assert_eq!(
            with_bar.required_height,
            without_bar.required_height + UNPINNED_BAR_HEIGHT as f64
        );
    }

    #[test]
    fn test_split_path_and_args_cross_platform() {
        let (t1, a1) = platform::split_path_and_args(
            "\"C:\\Program Files\\App\\app.exe\" --flag 1",
            None,
        );
        assert_eq!(t1, "C:\\Program Files\\App\\app.exe");
        assert_eq!(a1, Some("--flag 1".to_string()));

        let (t2, a2) = platform::split_path_and_args("/Applications/Safari.app --args foo", None);
        #[cfg(not(target_os = "windows"))]
        assert_eq!(t2, "/Applications/Safari.app");
        #[cfg(target_os = "windows")]
        assert_eq!(t2, "\\Applications\\Safari.app");
        assert_eq!(a2, Some("--args foo".to_string()));
    }

    #[test]
    fn test_get_settings_path() {
        let p = get_settings_path();
        assert!(p.ends_with("settings.json"));
        assert!(p.contains("TomAppSwitcher"));
    }
}
