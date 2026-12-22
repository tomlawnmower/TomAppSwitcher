use crate::platform::{
    create_fallback_icon, split_path_and_args, PlatformBackend, PlatformStatus, ResolvedApp,
    RunningWindow,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use std::path::Path;
use std::process::Command;

pub struct MacOsBackend;

fn run_jxa(script: &str) -> Result<String, String> {
    let out = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", script])
        .output()
        .map_err(|e| format!("Failed to invoke osascript: {}", e))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn read_image_file_as_data_uri(path: &str) -> Option<String> {
    let lower = path.to_lowercase();
    let mime = if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else {
        return None;
    };
    let bytes = std::fs::read(path).ok()?;
    Some(format!("data:{};base64,{}", mime, BASE64.encode(&bytes)))
}

impl PlatformBackend for MacOsBackend {
    fn list_running_windows(&self) -> Result<Vec<RunningWindow>, String> {
        let self_pid = std::process::id();
        let script = format!(
            r#"
ObjC.import('AppKit');
ObjC.import('CoreGraphics');

const selfPid = {};
const ws = $.NSWorkspace.sharedWorkspace;
const apps = ws.runningApplications;
const frontApp = ws.frontmostApplication;
const frontPid = frontApp ? frontApp.processIdentifier : -1;

const appByPid = {{}};
const results = [];

for (let i = 0; i < apps.count; i++) {{
  const app = apps.objectAtIndex(i);
  if (app.activationPolicy !== $.NSApplicationActivationPolicyRegular) continue;
  const pid = app.processIdentifier;
  if (pid === selfPid) continue;
  const name = app.localizedName ? ObjC.unwrap(app.localizedName) : 'App';
  const bundleId = app.bundleIdentifier ? ObjC.unwrap(app.bundleIdentifier) : null;
  const bundleUrl = app.bundleURL ? ObjC.unwrap(app.bundleURL.path) : null;
  const isHidden = Boolean(app.isHidden);
  appByPid[pid] = {{ pid, name, bundleId, bundleUrl, isHidden }};
}}

const seenPids = new Set();
const winList = $.CGWindowListCopyWindowInfo(
  $.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements,
  $.kCGNullWindowID
);
if (winList) {{
  const count = $.CFArrayGetCount(winList);
  for (let i = 0; i < count; i++) {{
    const info = ObjC.castRefToObject($.CFArrayGetValueAtIndex(winList, i));
    const pid = Number(ObjC.unwrap(info.objectForKey('kCGWindowOwnerPID')));
    const layer = Number(ObjC.unwrap(info.objectForKey('kCGWindowLayer')));
    if (layer !== 0 || !appByPid[pid]) continue;
    const winNum = Number(ObjC.unwrap(info.objectForKey('kCGWindowNumber')));
    const titleObj = info.objectForKey('kCGWindowName');
    const rawTitle = titleObj ? String(ObjC.unwrap(titleObj) || '') : '';
    const app = appByPid[pid];
    seenPids.add(pid);
    results.push({{
      windowId: `${{pid}}:${{winNum}}`,
      pid: pid,
      title: rawTitle || app.name,
      appName: app.name,
      executablePath: app.bundleUrl,
      appId: app.bundleId,
      isMinimized: false,
      isFocused: pid === frontPid,
      workspace: null
    }});
  }}
}}

// Include regular running apps that are currently minimized/hidden or on another Space
for (const key of Object.keys(appByPid)) {{
  const app = appByPid[key];
  if (!seenPids.has(app.pid)) {{
    results.push({{
      windowId: `${{app.pid}}:0`,
      pid: app.pid,
      title: app.name,
      appName: app.name,
      executablePath: app.bundleUrl,
      appId: app.bundleId,
      isMinimized: app.isHidden,
      isFocused: app.pid === frontPid,
      workspace: null
    }});
  }}
}}

JSON.stringify(results);
"#,
            self_pid
        );

        let output = run_jxa(&script)?;
        if output.is_empty() {
            return Ok(Vec::new());
        }
        serde_json::from_str::<Vec<RunningWindow>>(&output)
            .map_err(|e| format!("Failed to parse macOS window list: {}", e))
    }

    fn focus_window(&self, window_id: &str) -> Result<(), String> {
        let pid_str = window_id.split(':').next().unwrap_or(window_id);
        let pid: i32 = pid_str
            .trim()
            .parse()
            .map_err(|_| format!("Invalid macOS window id: {}", window_id))?;

        let script = format!(
            r#"
ObjC.import('AppKit');
const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier({});
if (app && !app.isNil()) {{
  app.unhide;
  app.activateWithOptions($.NSApplicationActivateIgnoringOtherApps | $.NSApplicationActivateAllWindows);
}}
"#,
            pid
        );
        run_jxa(&script).map(|_| ())
    }

    fn close_window(&self, window_id: &str) -> Result<(), String> {
        let pid_str = window_id.split(':').next().unwrap_or(window_id);
        let pid: i32 = pid_str
            .trim()
            .parse()
            .map_err(|_| format!("Invalid macOS window id: {}", window_id))?;

        let script = format!(
            r#"
ObjC.import('AppKit');
const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier({});
if (app && !app.isNil()) {{
  app.terminate;
}}
"#,
            pid
        );
        run_jxa(&script).map(|_| ())
    }

    fn launch_app(&self, target: &str, arguments: Option<&str>) -> Result<(), String> {
        let (clean_path, clean_args) = split_path_and_args(target, arguments);
        if clean_path.is_empty() {
            return Err("Path is empty".to_string());
        }

        std::thread::spawn(move || {
            let mut cmd = Command::new("open");
            if clean_path.ends_with(".app") {
                cmd.arg("-a").arg(&clean_path);
            } else {
                cmd.arg(&clean_path);
            }
            if let Some(ref args_str) = clean_args {
                if !args_str.trim().is_empty() {
                    cmd.arg("--args");
                    for part in args_str.split_whitespace() {
                        cmd.arg(part);
                    }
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
        if !Path::new(trimmed).exists() {
            return Ok(create_fallback_icon(trimmed));
        }
        if let Some(uri) = read_image_file_as_data_uri(trimmed) {
            return Ok(uri);
        }

        let escaped = trimmed.replace('\\', "\\\\").replace('\'', "\\'");
        let script = format!(
            r#"
ObjC.import('AppKit');
const ws = $.NSWorkspace.sharedWorkspace;
const img = ws.iconForFile('{}');
if (!img || img.isNil()) {{ ''; }} else {{
  img.setSize($.NSMakeSize(48, 48));
  const tiff = img.TIFFRepresentation;
  const rep = $.NSBitmapImageRep.imageRepWithData(tiff);
  const png = rep.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $({{}}));
  ObjC.unwrap(png.base64EncodedStringWithOptions(0));
}}
"#,
            escaped
        );

        match run_jxa(&script) {
            Ok(b64) if !b64.is_empty() => Ok(format!("data:image/png;base64,{}", b64)),
            _ => Ok(create_fallback_icon(trimmed)),
        }
    }

    fn resolve_item(&self, raw_path: &str) -> ResolvedApp {
        let (target, args) = split_path_and_args(raw_path, None);
        let path_buf = Path::new(&target);
        let name = path_buf
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string());

        let mut app_id = None;
        if target.ends_with(".app") {
            let plist = Path::new(&target).join("Contents/Info.plist");
            if plist.exists() {
                if let Ok(out) = Command::new("defaults")
                    .args(["read", &plist.to_string_lossy(), "CFBundleIdentifier"])
                    .output()
                {
                    if out.status.success() {
                        let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        if !id.is_empty() {
                            app_id = Some(id);
                        }
                    }
                }
            }
        }

        ResolvedApp {
            target_path: target,
            arguments: args,
            name: name.clone(),
            icon_path: None,
            executable_name: name,
            app_id,
        }
    }

    fn center_mouse_cursor(&self) {
        let _ = run_jxa(
            r#"
ObjC.import('CoreGraphics');
const bounds = $.CGDisplayBounds($.CGMainDisplayID());
const pt = $.CGPointMake(bounds.size.width / 2, bounds.size.height / 2);
$.CGWarpMouseCursorPosition(pt);
"#,
        );
    }

    fn status(&self) -> PlatformStatus {
        let ax_ok = run_jxa("ObjC.import('ApplicationServices'); $.AXIsProcessTrusted();")
            .map(|s| s.trim() == "true" || s.trim() == "1")
            .unwrap_or(false);

        PlatformStatus {
            os: "macos".to_string(),
            session: "cocoa".to_string(),
            supports_window_enumeration: true,
            supports_window_focus: true,
            supports_alt_tab_hook: false,
            accessibility_granted: ax_ok,
            notes: if ax_ok {
                None
            } else {
                Some("Grant Accessibility permission in System Settings for enhanced multi-window switching.".to_string())
            },
        }
    }
}
