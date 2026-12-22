use crate::platform::{
    create_fallback_icon, split_path_and_args, PlatformBackend, PlatformStatus, ResolvedApp,
    RunningWindow,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use std::path::Path;
use std::process::Command;

pub struct MacOsBackend;

fn run_jxa(script: &str) -> Result<String, String> {
    let osascript_bin = if Path::new("/usr/bin/osascript").exists() {
        "/usr/bin/osascript"
    } else {
        "osascript"
    };

    let out = Command::new(osascript_bin)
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
(() => {{
  ObjC.import('Foundation');
  ObjC.import('AppKit');
  ObjC.import('CoreGraphics');

  function isNil(obj) {{
    if (obj === null || obj === undefined) return true;
    try {{
      return typeof obj.isNil === 'function' && Boolean(obj.isNil());
    }} catch (_) {{
      return false;
    }}
  }}

  function unwrapStr(obj) {{
    if (isNil(obj)) return null;
    try {{
      const s = ObjC.unwrap(obj);
      return (s === null || s === undefined) ? null : String(s);
    }} catch (_) {{
      return null;
    }}
  }}

  function unwrapNum(obj, fallback) {{
    if (isNil(obj)) return fallback;
    try {{
      const v = ObjC.unwrap(obj);
      const n = Number(v);
      return isNaN(n) ? fallback : n;
    }} catch (_) {{
      return fallback;
    }}
  }}

  const selfPid = {};
  const ws = $.NSWorkspace.sharedWorkspace;
  const apps = ws.runningApplications;
  const frontApp = ws.frontmostApplication;
  const frontPid = isNil(frontApp) ? -1 : Number(frontApp.processIdentifier);

  const appByPid = {{}};
  const appOrder = [];

  if (!isNil(apps)) {{
    const appCount = Number(apps.count);
    for (let i = 0; i < appCount; i++) {{
      try {{
        const app = apps.objectAtIndex(i);
        if (isNil(app)) continue;
        // NSApplicationActivationPolicyRegular === 0
        if (Number(app.activationPolicy) !== 0) continue;

        const pid = Number(app.processIdentifier);
        // Skip invalid pids (e.g. -1 for apps still launching or quitting)
        if (!pid || pid <= 0 || pid === selfPid) continue;

        const name = unwrapStr(app.localizedName) || 'App';
        const bundleId = unwrapStr(app.bundleIdentifier);

        let bundlePath = null;
        const bUrl = app.bundleURL;
        if (!isNil(bUrl)) {{
          bundlePath = unwrapStr(bUrl.path);
        }}
        if (!bundlePath) {{
          const eUrl = app.executableURL;
          if (!isNil(eUrl)) {{
            bundlePath = unwrapStr(eUrl.path);
          }}
        }}

        const isHidden = Boolean(app.isHidden);
        const isActive = Boolean(app.isActive) || pid === frontPid;

        appByPid[pid] = {{ pid, name, bundleId, bundlePath, isHidden, isActive }};
        appOrder.push(pid);
      }} catch (_) {{}}
    }}
  }}

  const results = [];
  const seenPids = {{}};

  // Enrich with on-screen window list via CoreGraphics (gracefully optional)
  try {{
    // kCGWindowListOptionOnScreenOnly (1) | kCGWindowListExcludeDesktopElements (16) = 17
    const rawWinList = $.CGWindowListCopyWindowInfo(17, 0);
    if (!isNil(rawWinList)) {{
      const winList = ObjC.castRefToObject(rawWinList);
      if (!isNil(winList)) {{
        const count = Number(winList.count);
        for (let i = 0; i < count; i++) {{
          try {{
            const info = winList.objectAtIndex(i);
            if (isNil(info)) continue;

            const pid = unwrapNum(info.objectForKey('kCGWindowOwnerPID'), 0);
            const layer = unwrapNum(info.objectForKey('kCGWindowLayer'), -1);
            if (layer !== 0 || !appByPid[pid]) continue;

            const boundsObj = info.objectForKey('kCGWindowBounds');
            if (!isNil(boundsObj)) {{
              const w = unwrapNum(boundsObj.objectForKey('Width'), 100);
              const h = unwrapNum(boundsObj.objectForKey('Height'), 100);
              if (w < 50 || h < 50) continue;
            }}

            const winNum = unwrapNum(info.objectForKey('kCGWindowNumber'), 0);
            const rawTitle = unwrapStr(info.objectForKey('kCGWindowName')) || '';
            const app = appByPid[pid];

            // Without Screen Recording permission, kCGWindowName is empty for other apps;
            // keep one clean entry per PID when titles are unavailable.
            if (!rawTitle && seenPids[pid]) continue;

            seenPids[pid] = true;
            results.push({{
              windowId: `${{pid}}:${{winNum}}`,
              pid: pid,
              title: rawTitle || app.name,
              appName: app.name,
              executablePath: app.bundlePath,
              appId: app.bundleId,
              isMinimized: false,
              isFocused: app.isActive,
              workspace: null
            }});
          }} catch (_) {{}}
        }}
      }}
    }}
  }} catch (_) {{}}

  // Include all remaining regular running apps (minimized, hidden, other Spaces, or CG fallback)
  for (let i = 0; i < appOrder.length; i++) {{
    const app = appByPid[appOrder[i]];
    if (!seenPids[app.pid]) {{
      results.push({{
        windowId: `${{app.pid}}:0`,
        pid: app.pid,
        title: app.name,
        appName: app.name,
        executablePath: app.bundlePath,
        appId: app.bundleId,
        isMinimized: app.isHidden,
        isFocused: app.isActive,
        workspace: null
      }});
    }}
  }}

  return JSON.stringify(results);
}})();
"#,
            self_pid
        );

        let output = run_jxa(&script)?;
        if output.is_empty() {
            return Ok(Vec::new());
        }
        serde_json::from_str::<Vec<RunningWindow>>(&output)
            .map_err(|e| format!("Failed to parse macOS window list: {} (raw: {})", e, output))
    }

    fn focus_window(&self, window_id: &str) -> Result<(), String> {
        let pid_str = window_id.split(':').next().unwrap_or(window_id);
        let pid: i32 = pid_str
            .trim()
            .parse()
            .map_err(|_| format!("Invalid macOS window id: {}", window_id))?;

        let script = format!(
            r#"
(() => {{
  ObjC.import('AppKit');
  const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier({});
  if (app && !(typeof app.isNil === 'function' && app.isNil())) {{
    try {{ app.unhide; }} catch (_) {{}}
    // NSApplicationActivateAllWindows (1) | NSApplicationActivateIgnoringOtherApps (2) = 3
    app.activateWithOptions(3);
  }}
}})();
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
(() => {{
  ObjC.import('AppKit');
  const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier({});
  if (app && !(typeof app.isNil === 'function' && app.isNil())) {{
    app.terminate;
  }}
}})();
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
            let open_bin = if Path::new("/usr/bin/open").exists() {
                "/usr/bin/open"
            } else {
                "open"
            };
            let mut cmd = Command::new(open_bin);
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
(() => {{
  ObjC.import('AppKit');
  function isNil(o) {{ return !o || (typeof o.isNil === 'function' && o.isNil()); }}
  const ws = $.NSWorkspace.sharedWorkspace;
  const img = ws.iconForFile('{}');
  if (isNil(img)) return '';
  img.setSize($.NSMakeSize(48, 48));
  const tiff = img.TIFFRepresentation;
  if (isNil(tiff)) return '';
  const rep = $.NSBitmapImageRep.imageRepWithData(tiff);
  if (isNil(rep)) return '';
  // NSBitmapImageFileTypePNG === 4
  const png = rep.representationUsingTypeProperties(4, $({{}}));
  if (isNil(png)) return '';
  return ObjC.unwrap(png.base64EncodedStringWithOptions(0));
}})();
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
                let defaults_bin = if Path::new("/usr/bin/defaults").exists() {
                    "/usr/bin/defaults"
                } else {
                    "defaults"
                };
                if let Ok(out) = Command::new(defaults_bin)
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
(() => {
  ObjC.import('CoreGraphics');
  const bounds = $.CGDisplayBounds($.CGMainDisplayID());
  const pt = $.CGPointMake(bounds.size.width / 2, bounds.size.height / 2);
  $.CGWarpMouseCursorPosition(pt);
})();
"#,
        );
    }

    fn status(&self) -> PlatformStatus {
        let ax_ok = run_jxa(
            "(() => { try { ObjC.import('ApplicationServices'); return String(Boolean($.AXIsProcessTrusted())); } catch (_) { return 'false'; } })();",
        )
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
