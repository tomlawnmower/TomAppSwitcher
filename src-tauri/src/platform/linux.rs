use crate::platform::{
    create_fallback_icon, split_path_and_args, PlatformBackend, PlatformStatus, ResolvedApp,
    RunningWindow,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct LinuxBackend;

#[derive(Debug, Clone, PartialEq)]
enum LinuxSession {
    X11,
    Hyprland,
    Sway,
    KdeWayland,
    GnomeWayland,
    WaylandOther,
}

fn detect_session() -> LinuxSession {
    if std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return LinuxSession::Hyprland;
    }
    if std::env::var("SWAYSOCK")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return LinuxSession::Sway;
    }

    let session_type = std::env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_lowercase();
    let wayland_display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();

    if session_type == "wayland" || !wayland_display.is_empty() {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .to_lowercase();
        if desktop.contains("kde") || desktop.contains("plasma") {
            return LinuxSession::KdeWayland;
        }
        if desktop.contains("gnome") {
            return LinuxSession::GnomeWayland;
        }
        return LinuxSession::WaylandOther;
    }

    LinuxSession::X11
}

fn read_proc_exe(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    std::fs::read_link(format!("/proc/{}/exe", pid))
        .ok()
        .map(|p| p.to_string_lossy().to_string())
}

// --- X11 EWMH Backend (x11rb) ---

fn x11_list_windows() -> Result<Vec<RunningWindow>, String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    let (conn, screen_num) =
        x11rb::connect(None).map_err(|e| format!("Failed to connect to X11: {}", e))?;
    let root = conn.setup().roots[screen_num].root;
    let self_pid = std::process::id();

    let intern = |name: &[u8]| -> Result<u32, String> {
        conn.intern_atom(false, name)
            .map_err(|e| e.to_string())?
            .reply()
            .map(|r| r.atom)
            .map_err(|e| e.to_string())
    };

    let atom_client_list = intern(b"_NET_CLIENT_LIST")?;
    let atom_active_window = intern(b"_NET_ACTIVE_WINDOW")?;
    let atom_wm_name = intern(b"_NET_WM_NAME")?;
    let atom_utf8 = intern(b"UTF8_STRING")?;
    let atom_wm_pid = intern(b"_NET_WM_PID")?;
    let atom_wm_state = intern(b"_NET_WM_STATE")?;
    let atom_wm_state_hidden = intern(b"_NET_WM_STATE_HIDDEN")?;
    let atom_wm_desktop = intern(b"_NET_WM_DESKTOP")?;

    let active_win: u32 = conn
        .get_property(false, root, atom_active_window, AtomEnum::WINDOW, 0, 1)
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| r.value32()?.next())
        .unwrap_or(0);

    let prop = conn
        .get_property(false, root, atom_client_list, AtomEnum::WINDOW, 0, 1024)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;

    let mut windows = Vec::new();
    let Some(win_ids) = prop.value32() else {
        return Ok(windows);
    };

    for win in win_ids {
        let pid = conn
            .get_property(false, win, atom_wm_pid, AtomEnum::CARDINAL, 0, 1)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32()?.next())
            .unwrap_or(0);

        if pid == self_pid {
            continue;
        }

        // Title: prefer _NET_WM_NAME (UTF-8), fallback to legacy WM_NAME
        let title = conn
            .get_property(false, win, atom_wm_name, atom_utf8, 0, 512)
            .ok()
            .and_then(|c| c.reply().ok())
            .filter(|r| !r.value.is_empty())
            .map(|r| String::from_utf8_lossy(&r.value).to_string())
            .or_else(|| {
                conn.get_property(false, win, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 512)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .filter(|r| !r.value.is_empty())
                    .map(|r| String::from_utf8_lossy(&r.value).to_string())
            })
            .unwrap_or_default();

        if title.trim().is_empty() {
            continue;
        }

        // WM_CLASS: instance\0class\0
        let wm_class = conn
            .get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| {
                let parts: Vec<String> = r
                    .value
                    .split(|&b| b == 0)
                    .filter(|s| !s.is_empty())
                    .map(|s| String::from_utf8_lossy(s).to_string())
                    .collect();
                parts.last().cloned()
            });

        let is_minimized = conn
            .get_property(false, win, atom_wm_state, AtomEnum::ATOM, 0, 32)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|mut it| it.any(|a| a == atom_wm_state_hidden)))
            .unwrap_or(false);

        let workspace = conn
            .get_property(false, win, atom_wm_desktop, AtomEnum::CARDINAL, 0, 1)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32()?.next())
            .map(|d| d.to_string());

        let executable_path = read_proc_exe(pid);
        let app_name = wm_class
            .clone()
            .or_else(|| {
                executable_path.as_deref().and_then(|p| {
                    Path::new(p)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_string())
                })
            })
            .unwrap_or_else(|| title.clone());

        windows.push(RunningWindow {
            window_id: format!("x11:{}", win),
            pid,
            title,
            app_name,
            executable_path,
            app_id: wm_class.map(|c| c.to_lowercase()),
            is_minimized,
            is_focused: win == active_win,
            workspace,
        });
    }

    Ok(windows)
}

fn x11_send_client_message(window_id: u32, atom_name: &[u8], data: [u32; 5]) -> Result<(), String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};

    let (conn, screen_num) =
        x11rb::connect(None).map_err(|e| format!("Failed to connect to X11: {}", e))?;
    let root = conn.setup().roots[screen_num].root;

    let atom = conn
        .intern_atom(false, atom_name)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?
        .atom;

    let event = ClientMessageEvent::new(32, window_id, atom, data);
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )
    .map_err(|e| e.to_string())?;
    conn.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn x11_focus_window(win: u32) -> Result<(), String> {
    x11_send_client_message(win, b"_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0])
}

fn x11_close_window(win: u32) -> Result<(), String> {
    x11_send_client_message(win, b"_NET_CLOSE_WINDOW", [0, 2, 0, 0, 0])
}

// --- Wayland Compositor Adapters ---

fn hyprland_list_windows() -> Result<Vec<RunningWindow>, String> {
    let out = Command::new("hyprctl")
        .args(["-j", "clients"])
        .output()
        .map_err(|e| format!("hyprctl failed: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    let val: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let self_pid = std::process::id();
    let mut windows = Vec::new();
    if let Some(arr) = val.as_array() {
        for item in arr {
            let pid = item.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            if pid == self_pid {
                continue;
            }
            let addr = item.get("address").and_then(|v| v.as_str()).unwrap_or("");
            if addr.is_empty() {
                continue;
            }
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let class = item
                .get("class")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let workspace = item
                .get("workspace")
                .and_then(|w| w.get("name"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let focused = item
                .get("focusHistoryID")
                .and_then(|v| v.as_i64())
                .map(|id| id == 0)
                .unwrap_or(false);

            windows.push(RunningWindow {
                window_id: format!("hypr:{}", addr),
                pid,
                title: if title.is_empty() { class.clone() } else { title },
                app_name: class.clone(),
                executable_path: read_proc_exe(pid),
                app_id: if class.is_empty() {
                    None
                } else {
                    Some(class.to_lowercase())
                },
                is_minimized: false,
                is_focused: focused,
                workspace,
            });
        }
    }
    Ok(windows)
}

fn sway_collect_nodes(node: &serde_json::Value, self_pid: u32, out: &mut Vec<RunningWindow>) {
    if let Some(pid) = node.get("pid").and_then(|v| v.as_u64()) {
        let pid_u32 = pid as u32;
        if pid_u32 != 0 && pid_u32 != self_pid {
            let con_id = node.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let title = node
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let app_id = node
                .get("app_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| {
                    node.get("window_properties")
                        .and_then(|p| p.get("class"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                });
            let focused = node
                .get("focused")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if con_id != 0 {
                let app_name = app_id.clone().unwrap_or_else(|| title.clone());
                out.push(RunningWindow {
                    window_id: format!("sway:{}", con_id),
                    pid: pid_u32,
                    title,
                    app_name,
                    executable_path: read_proc_exe(pid_u32),
                    app_id: app_id.map(|s| s.to_lowercase()),
                    is_minimized: false,
                    is_focused: focused,
                    workspace: None,
                });
            }
        }
    }

    for key in ["nodes", "floating_nodes"] {
        if let Some(children) = node.get(key).and_then(|v| v.as_array()) {
            for child in children {
                sway_collect_nodes(child, self_pid, out);
            }
        }
    }
}

fn sway_list_windows() -> Result<Vec<RunningWindow>, String> {
    let out = Command::new("swaymsg")
        .args(["-t", "get_tree"])
        .output()
        .map_err(|e| format!("swaymsg failed: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    let val: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let mut windows = Vec::new();
    sway_collect_nodes(&val, std::process::id(), &mut windows);
    Ok(windows)
}

// --- Desktop Entry & Icon Helpers ---

fn parse_desktop_file(path: &str) -> Option<ResolvedApp> {
    if !path.ends_with(".desktop") {
        return None;
    }
    let content = std::fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name = None;
    let mut exec = None;
    let mut icon = None;
    let mut wm_class = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "Name" if name.is_none() => name = Some(v.trim().to_string()),
                "Exec" if exec.is_none() => {
                    // Strip freedesktop field codes (%u, %U, %f, %F, etc.)
                    let cleaned: Vec<&str> = v
                        .split_whitespace()
                        .filter(|tok| !tok.starts_with('%'))
                        .collect();
                    exec = Some(cleaned.join(" "));
                }
                "Icon" if icon.is_none() => icon = Some(v.trim().to_string()),
                "StartupWMClass" if wm_class.is_none() => {
                    wm_class = Some(v.trim().to_lowercase())
                }
                _ => {}
            }
        }
    }

    let exec_str = exec.unwrap_or_else(|| path.to_string());
    let (target_path, arguments) = split_path_and_args(&exec_str, None);
    let executable_name = Path::new(&target_path)
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string());

    let resolved_icon = icon.and_then(|ic| find_linux_icon(&ic));

    Some(ResolvedApp {
        target_path,
        arguments,
        name,
        icon_path: resolved_icon,
        executable_name,
        app_id: wm_class,
    })
}

fn find_linux_icon(icon_name: &str) -> Option<String> {
    let p = Path::new(icon_name);
    if p.is_absolute() && p.exists() {
        return Some(icon_name.to_string());
    }

    let mut search_roots: Vec<PathBuf> = vec![
        PathBuf::from("/usr/share/icons/hicolor/48x48/apps"),
        PathBuf::from("/usr/share/icons/hicolor/64x64/apps"),
        PathBuf::from("/usr/share/icons/hicolor/scalable/apps"),
        PathBuf::from("/usr/share/pixmaps"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        search_roots.insert(
            0,
            PathBuf::from(&home).join(".local/share/icons/hicolor/48x48/apps"),
        );
        search_roots.insert(
            1,
            PathBuf::from(&home).join(".local/share/icons/hicolor/scalable/apps"),
        );
    }

    for dir in search_roots {
        for ext in ["png", "svg", "xpm"] {
            let candidate = dir.join(format!("{}.{}", icon_name, ext));
            if candidate.exists() {
                return Some(candidate.to_string_lossy().to_string());
            }
        }
    }
    None
}

fn read_image_file_as_data_uri(path: &str) -> Option<String> {
    let lower = path.to_lowercase();
    let mime = if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else {
        return None;
    };
    let bytes = std::fs::read(path).ok()?;
    Some(format!("data:{};base64,{}", mime, BASE64.encode(&bytes)))
}

impl PlatformBackend for LinuxBackend {
    fn list_running_windows(&self) -> Result<Vec<RunningWindow>, String> {
        match detect_session() {
            LinuxSession::X11 => x11_list_windows(),
            LinuxSession::Hyprland => hyprland_list_windows(),
            LinuxSession::Sway => sway_list_windows(),
            _ => {
                // Fallback: try XWayland/X11 if DISPLAY is available
                if std::env::var("DISPLAY").is_ok() {
                    x11_list_windows().or_else(|_| Ok(Vec::new()))
                } else {
                    Ok(Vec::new())
                }
            }
        }
    }

    fn focus_window(&self, window_id: &str) -> Result<(), String> {
        if let Some(id_str) = window_id.strip_prefix("x11:") {
            let win: u32 = id_str.parse().map_err(|_| "Invalid X11 window ID")?;
            return x11_focus_window(win);
        }
        if let Some(addr) = window_id.strip_prefix("hypr:") {
            let status = Command::new("hyprctl")
                .args(["dispatch", "focuswindow", &format!("address:{}", addr)])
                .status()
                .map_err(|e| e.to_string())?;
            return if status.success() {
                Ok(())
            } else {
                Err("hyprctl focuswindow failed".to_string())
            };
        }
        if let Some(con_id) = window_id.strip_prefix("sway:") {
            let status = Command::new("swaymsg")
                .arg(format!("[con_id={}] focus", con_id))
                .status()
                .map_err(|e| e.to_string())?;
            return if status.success() {
                Ok(())
            } else {
                Err("swaymsg focus failed".to_string())
            };
        }
        Err(format!("Unsupported Linux window ID: {}", window_id))
    }

    fn close_window(&self, window_id: &str) -> Result<(), String> {
        if let Some(id_str) = window_id.strip_prefix("x11:") {
            let win: u32 = id_str.parse().map_err(|_| "Invalid X11 window ID")?;
            return x11_close_window(win);
        }
        if let Some(addr) = window_id.strip_prefix("hypr:") {
            let _ = Command::new("hyprctl")
                .args(["dispatch", "closewindow", &format!("address:{}", addr)])
                .status();
            return Ok(());
        }
        if let Some(con_id) = window_id.strip_prefix("sway:") {
            let _ = Command::new("swaymsg")
                .arg(format!("[con_id={}] kill", con_id))
                .status();
            return Ok(());
        }
        Err(format!("Unsupported Linux window ID: {}", window_id))
    }

    fn launch_app(&self, target: &str, arguments: Option<&str>) -> Result<(), String> {
        let (clean_path, clean_args) = split_path_and_args(target, arguments);
        if clean_path.is_empty() {
            return Err("Path is empty".to_string());
        }

        std::thread::spawn(move || {
            if clean_path.ends_with(".desktop") {
                if let Some(stem) = Path::new(&clean_path).file_stem().and_then(|s| s.to_str()) {
                    if Command::new("gtk-launch").arg(stem).spawn().is_ok() {
                        return;
                    }
                }
            }

            if clean_path.starts_with("http://") || clean_path.starts_with("https://") {
                let _ = open::that(&clean_path);
                return;
            }

            let mut cmd = Command::new(&clean_path);
            if let Some(ref args_str) = clean_args {
                for part in args_str.split_whitespace() {
                    cmd.arg(part);
                }
            }
            if cmd.spawn().is_err() {
                let _ = open::that(&clean_path);
            }
        });

        Ok(())
    }

    fn extract_icon(&self, path: &str) -> Result<String, String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Ok(create_fallback_icon(trimmed));
        }
        if trimmed.starts_with("data:image/") {
            return Ok(trimmed.to_string());
        }
        if let Some(uri) = read_image_file_as_data_uri(trimmed) {
            return Ok(uri);
        }
        if trimmed.ends_with(".desktop") {
            if let Some(resolved) = parse_desktop_file(trimmed) {
                if let Some(ic) = resolved.icon_path {
                    if let Some(uri) = read_image_file_as_data_uri(&ic) {
                        return Ok(uri);
                    }
                }
            }
        }
        // Try looking up icon by executable basename in freedesktop icon themes
        if let Some(stem) = Path::new(trimmed).file_stem().and_then(|s| s.to_str()) {
            if let Some(icon_file) = find_linux_icon(&stem.to_lowercase()) {
                if let Some(uri) = read_image_file_as_data_uri(&icon_file) {
                    return Ok(uri);
                }
            }
        }
        Ok(create_fallback_icon(trimmed))
    }

    fn resolve_item(&self, raw_path: &str) -> ResolvedApp {
        if let Some(desktop) = parse_desktop_file(raw_path.trim()) {
            return desktop;
        }
        let (target, args) = split_path_and_args(raw_path, None);
        let path_buf = Path::new(&target);
        let name = path_buf
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string());
        let executable_name = path_buf
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string());

        ResolvedApp {
            target_path: target,
            arguments: args,
            name: name.clone(),
            icon_path: None,
            executable_name,
            app_id: name.map(|n| n.to_lowercase()),
        }
    }

    fn center_mouse_cursor(&self) {
        // Optional on Linux; compositor-dependent
    }

    fn status(&self) -> PlatformStatus {
        let session = detect_session();
        let (session_name, supports_enum, supports_focus, notes) = match session {
            LinuxSession::X11 => ("x11", true, true, None),
            LinuxSession::Hyprland => (
                "wayland-hyprland",
                true,
                true,
                Some("Bind your compositor shortcut to `tom-app-switcher --toggle` for Wayland global hotkeys.".to_string()),
            ),
            LinuxSession::Sway => (
                "wayland-sway",
                true,
                true,
                Some("Bind your compositor shortcut to `tom-app-switcher --toggle` for Wayland global hotkeys.".to_string()),
            ),
            LinuxSession::KdeWayland => (
                "wayland-kde",
                false,
                false,
                Some("Bind a KDE Global Shortcut to `tom-app-switcher --toggle`. X11 session provides full window switching.".to_string()),
            ),
            LinuxSession::GnomeWayland => (
                "wayland-gnome",
                false,
                false,
                Some("Bind a GNOME Custom Shortcut to `tom-app-switcher --toggle`. GNOME Wayland restricts third-party window focusing.".to_string()),
            ),
            LinuxSession::WaylandOther => (
                "wayland",
                false,
                false,
                Some("Bind a compositor shortcut to `tom-app-switcher --toggle`.".to_string()),
            ),
        };

        PlatformStatus {
            os: "linux".to_string(),
            session: session_name.to_string(),
            supports_window_enumeration: supports_enum,
            supports_window_focus: supports_focus,
            supports_alt_tab_hook: false,
            accessibility_granted: true,
            notes,
        }
    }
}
