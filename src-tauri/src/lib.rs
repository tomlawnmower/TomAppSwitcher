use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager,
};

mod commands;
mod hotkey;
mod matcher;
mod platform;
mod settings;

pub struct AppState {
    pub is_edit_mode: AtomicBool,
    pub is_modal_open: AtomicBool,
    pub has_unpinned_bar: AtomicBool,
    pub last_cycled_window: Mutex<Option<String>>,
    pub suppress_blur_until: Mutex<Option<Instant>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            is_edit_mode: AtomicBool::new(false),
            is_modal_open: AtomicBool::new(false),
            has_unpinned_bar: AtomicBool::new(false),
            last_cycled_window: Mutex::new(None),
            suppress_blur_until: Mutex::new(None),
        }
    }
}

/// Centers the window on the monitor that holds the mouse cursor.
/// Returns false if the monitor could not be determined.
fn center_window_on_cursor_monitor(
    app: &tauri::AppHandle,
    window: &tauri::WebviewWindow,
    logical_width: f64,
    logical_height: f64,
) -> bool {
    let Ok(cursor) = app.cursor_position() else {
        return false;
    };
    let Ok(monitors) = app.available_monitors() else {
        return false;
    };

    if cfg!(target_os = "macos") {
        // macOS: cursor uses the primary scale, monitors use their own, so compare in logical points
        let primary_scale = app
            .primary_monitor()
            .ok()
            .flatten()
            .map(|m| m.scale_factor())
            .unwrap_or(1.0);
        let (cx, cy) = (cursor.x / primary_scale, cursor.y / primary_scale);
        for m in &monitors {
            let scale = m.scale_factor();
            let (x, y) = (m.position().x as f64 / scale, m.position().y as f64 / scale);
            let (w, h) = (m.size().width as f64 / scale, m.size().height as f64 / scale);
            if cx >= x && cx < x + w && cy >= y && cy < y + h {
                let _ = window.set_position(tauri::LogicalPosition::new(
                    x + (w - logical_width) / 2.0,
                    y + (h - logical_height) / 2.0,
                ));
                return true;
            }
        }
        return false;
    }

    for m in &monitors {
        let (x, y) = (m.position().x as f64, m.position().y as f64);
        let (w, h) = (m.size().width as f64, m.size().height as f64);
        if cursor.x >= x && cursor.x < x + w && cursor.y >= y && cursor.y < y + h {
            let scale = m.scale_factor();
            let _ = window.set_position(tauri::PhysicalPosition::new(
                (x + (w - logical_width * scale) / 2.0) as i32,
                (y + (h - logical_height * scale) / 2.0) as i32,
            ));
            return true;
        }
    }
    false
}

pub fn activate_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let settings = settings::load_settings();
        let backend = platform::get_backend();
        let running = match backend.list_running_windows() {
            Ok(wins) => wins,
            Err(e) => {
                let msg = format!("[activate_window] list_running_windows error: {}", e);
                eprintln!("{}", msg);
                commands::log_to_file(&msg);
                Vec::new()
            }
        };
        let snapshot = matcher::build_snapshot(&settings.app_list, &running);

        let show_unpinned_bar =
            settings.show_unpinned_running && !snapshot.unpinned_windows.is_empty();

        if let Some(state) = app.try_state::<AppState>() {
            state
                .has_unpinned_bar
                .store(show_unpinned_bar, Ordering::Relaxed);
            if let Ok(mut guard) = state.suppress_blur_until.lock() {
                *guard = Some(Instant::now() + Duration::from_millis(320));
            }
        }

        let _ = window.set_decorations(!settings.frameless_overlay);
        let _ = window.set_always_on_top(true);
        let _ = window.set_skip_taskbar(settings.frameless_overlay);

        let _ = commands::resize_window_to_grid_internal(
            &window,
            settings.rows,
            settings.columns,
            settings.cell_width,
            settings.cell_height,
            show_unpinned_bar,
        );

        let mut placed = false;
        if settings.position_mode == "cursor_monitor" {
            let dims = commands::calculate_switcher_window_dimensions(
                settings.rows,
                settings.columns,
                settings.cell_width,
                settings.cell_height,
                show_unpinned_bar,
            );
            placed = center_window_on_cursor_monitor(
                app,
                &window,
                dims.required_width,
                dims.required_height,
            );
        }
        if !placed && settings.position_mode != "remember_position" {
            let _ = window.center();
        }

        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();

        if settings.center_mouse_on_startup {
            backend.center_mouse_cursor();
        }

        let _ = window.emit("switcher://activated", &snapshot);
    }
}

pub fn toggle_switcher(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let is_visible = window.is_visible().unwrap_or(false);
        let is_focused = window.is_focused().unwrap_or(false);

        if commands::should_toggle_show(is_visible, is_focused) {
            activate_window(app);
        } else {
            let _ = window.hide();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // Supports `tom-app-switcher --toggle` (essential for Linux Wayland compositor keybinds)
            if args.iter().any(|a| a == "--toggle") {
                toggle_switcher(app);
            } else {
                activate_window(app);
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        & !tauri_plugin_window_state::StateFlags::SIZE
                        & !tauri_plugin_window_state::StateFlags::MAXIMIZED
                        & !tauri_plugin_window_state::StateFlags::VISIBLE,
                )
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                if commands::determine_window_close_action(true)
                    == commands::WindowCloseAction::HideToSystemTray
                {
                    commands::log_to_file(
                        "[Window Event] CloseRequested -> hiding to system tray",
                    );
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            tauri::WindowEvent::Focused(false) => {
                let settings = settings::load_settings();
                if !settings.auto_hide_on_blur {
                    return;
                }
                if let Some(state) = window.app_handle().try_state::<AppState>() {
                    if state.is_edit_mode.load(Ordering::Relaxed)
                        || state.is_modal_open.load(Ordering::Relaxed)
                    {
                        return;
                    }
                    if let Ok(guard) = state.suppress_blur_until.lock() {
                        if let Some(until) = *guard {
                            if Instant::now() < until {
                                return;
                            }
                        }
                    }
                }
                if window.is_visible().unwrap_or(false) {
                    let _ = window.hide();
                }
            }
            tauri::WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                commands::log_to_file(&format!(
                    "[Window Event] ScaleFactorChanged -> {}",
                    scale_factor
                ));
                if let Some(main_win) = window.app_handle().get_webview_window("main") {
                    let settings = settings::load_settings();
                    let has_unpinned = window
                        .app_handle()
                        .try_state::<AppState>()
                        .map(|s| s.has_unpinned_bar.load(Ordering::Relaxed))
                        .unwrap_or(false);
                    let _ = commands::resize_window_to_grid_internal(
                        &main_win,
                        settings.rows,
                        settings.columns,
                        settings.cell_width,
                        settings.cell_height,
                        has_unpinned,
                    );
                }
            }
            tauri::WindowEvent::Resized(size) => {
                if let Some(main_win) = window.app_handle().get_webview_window("main") {
                    let settings = settings::load_settings();
                    let has_unpinned = window
                        .app_handle()
                        .try_state::<AppState>()
                        .map(|s| s.has_unpinned_bar.load(Ordering::Relaxed))
                        .unwrap_or(false);
                    let dims = commands::calculate_switcher_window_dimensions(
                        settings.rows,
                        settings.columns,
                        settings.cell_width,
                        settings.cell_height,
                        has_unpinned,
                    );
                    let scale_factor = window.scale_factor().unwrap_or(1.0);
                    let expected_phys_w = (dims.required_width * scale_factor).round() as u32;
                    let expected_phys_h = (dims.required_height * scale_factor).round() as u32;

                    let is_maximized = window.is_maximized().unwrap_or(false);
                    let size_mismatch = (size.width as i32 - expected_phys_w as i32).abs() > 4
                        || (size.height as i32 - expected_phys_h as i32).abs() > 4;

                    if is_maximized || size_mismatch {
                        let _ = commands::resize_window_to_grid_internal(
                            &main_win,
                            settings.rows,
                            settings.columns,
                            settings.cell_width,
                            settings.cell_height,
                            has_unpinned,
                        );
                    }
                }
            }
            _ => {}
        })
        .setup(|app| {
            let show_i =
                MenuItem::with_id(app, "show", "Show TomAppSwitcher", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

            let mut builder = TrayIconBuilder::new().menu(&menu);
            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            }

            let _tray = builder
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => activate_window(app),
                    "quit" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.destroy();
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_switcher(tray.app_handle());
                    }
                })
                .build(app)?;

            let settings = settings::load_settings();
            if let Err(e) = hotkey::register_hotkey(app.handle(), &settings.modifier, &settings.key)
            {
                eprintln!("[Startup] {}", e);
            }

            activate_window(app.handle());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::suspend_hotkey,
            commands::resume_hotkey,
            commands::get_switcher_snapshot,
            commands::get_running_windows,
            commands::switch_or_launch,
            commands::focus_window,
            commands::close_running_window,
            commands::launch_app,
            commands::set_ui_state,
            commands::resize_window_to_grid,
            commands::extract_icon,
            commands::resolve_item,
            commands::pick_file,
            commands::pick_image,
            commands::center_cursor,
            commands::hide_window,
            commands::get_settings_path,
            commands::open_settings_folder,
            commands::get_platform_status,
            commands::exit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TomAppSwitcher");
}
