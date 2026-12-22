use crate::platform::{
    create_fallback_icon, normalize_launch_path, split_path_and_args, PlatformBackend,
    PlatformStatus, ResolvedApp, RunningWindow,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use image::{ImageBuffer, Rgba};
use std::ffi::{OsStr, OsString};
use std::io::Cursor;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HMODULE, HWND, LPARAM, MAX_PATH};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, SelectObject, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Shell::{ShellExecuteW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, DestroyIcon, EnumChildWindows, EnumWindows,
    GetClassNameW, GetForegroundWindow, GetIconInfo, GetSystemMetrics, GetWindowLongW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    PostMessageW, SetCursorPos, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, ICONINFO,
    SM_CXSCREEN, SM_CYSCREEN, SW_RESTORE, SW_SHOWNORMAL, WM_CLOSE, WS_EX_TOOLWINDOW,
};

const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct WindowsBackend;

struct EnumState {
    self_pid: u32,
    foreground_hwnd: HWND,
    windows: Vec<RunningWindow>,
}

struct ChildPidSearch {
    host_pid: u32,
    found_pid: Option<u32>,
}

fn query_process_exe(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf: Vec<u16> = vec![0; (MAX_PATH as usize) * 4];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok != 0 && size > 0 {
            buf.truncate(size as usize);
            let path = OsString::from_wide(&buf).to_string_lossy().to_string();
            if !path.is_empty() {
                return Some(path);
            }
        }
    }
    None
}

unsafe extern "system" fn enum_child_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = &mut *(lparam as *mut ChildPidSearch);
    let mut child_pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut child_pid);
    if child_pid != 0 && child_pid != search.host_pid {
        search.found_pid = Some(child_pid);
        return 0; // Stop enumerating
    }
    1
}

fn resolve_uwp_child_pid(hwnd: HWND, host_pid: u32) -> Option<u32> {
    let mut search = ChildPidSearch {
        host_pid,
        found_pid: None,
    };
    unsafe {
        EnumChildWindows(
            hwnd,
            Some(enum_child_proc),
            &mut search as *mut ChildPidSearch as LPARAM,
        );
    }
    search.found_pid
}

fn get_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    unsafe {
        let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len > 0 {
            return OsString::from_wide(&buf[..len as usize])
                .to_string_lossy()
                .to_string();
        }
    }
    String::new()
}

fn get_window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf: Vec<u16> = vec![0; (len + 1) as usize];
        let read = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if read > 0 {
            return OsString::from_wide(&buf[..read as usize])
                .to_string_lossy()
                .to_string();
        }
    }
    String::new()
}

fn is_window_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    unsafe {
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        );
        hr == 0 && cloaked != 0
    }
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam as *mut EnumState);

    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }

    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
    if (ex_style as u32 & WS_EX_TOOLWINDOW) != 0 {
        return 1;
    }

    if is_window_cloaked(hwnd) {
        return 1;
    }

    let title = get_window_title(hwnd);
    if title.trim().is_empty() {
        return 1;
    }

    let class_name = get_window_class(hwnd);
    if matches!(
        class_name.as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
    ) {
        return 1;
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 || pid == state.self_pid {
        return 1;
    }

    let mut exe_path = query_process_exe(pid);

    // Resolve real app executable for UWP / Store apps hosted inside ApplicationFrameHost.exe
    if let Some(ref p) = exe_path {
        if p.to_lowercase().ends_with("applicationframehost.exe") {
            if let Some(real_pid) = resolve_uwp_child_pid(hwnd, pid) {
                if let Some(real_exe) = query_process_exe(real_pid) {
                    exe_path = Some(real_exe);
                }
            }
        }
    }

    let (app_name, app_id) = match exe_path.as_deref() {
        Some(path) => {
            let stem = Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&title)
                .to_string();
            (stem.clone(), Some(stem.to_lowercase()))
        }
        None => (title.clone(), None),
    };

    let is_minimized = IsIconic(hwnd) != 0;
    let is_focused = hwnd == state.foreground_hwnd;

    state.windows.push(RunningWindow {
        window_id: (hwnd as isize).to_string(),
        pid,
        title,
        app_name,
        executable_path: exe_path,
        app_id,
        is_minimized,
        is_focused,
        workspace: None,
    });

    1
}

pub fn expand_windows_env_vars(path: &str) -> String {
    if !path.contains('%') {
        return path.to_string();
    }

    let src_wide: Vec<u16> = OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut dst_wide = vec![0u16; 2048];
    unsafe {
        let len = ExpandEnvironmentStringsW(
            src_wide.as_ptr(),
            dst_wide.as_mut_ptr(),
            dst_wide.len() as u32,
        );
        if len > 0 && (len as usize) < dst_wide.len() {
            dst_wide.truncate((len - 1) as usize);
            return OsString::from_wide(&dst_wide).to_string_lossy().to_string();
        }
    }
    path.to_string()
}

pub fn process_icon_pixels(
    width: u32,
    height: u32,
    color_buffer: &[u8],
    mask_buffer: Option<&[u8]>,
) -> ImageBuffer<Rgba<u8>, Vec<u8>> {
    let has_alpha = color_buffer.chunks_exact(4).any(|p| p[3] > 0);
    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(width, height);

    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let b = color_buffer[idx];
            let g = color_buffer[idx + 1];
            let r = color_buffer[idx + 2];
            let a = if has_alpha {
                color_buffer[idx + 3]
            } else if let Some(mask) = mask_buffer {
                if mask[idx] > 0 || mask[idx + 1] > 0 || mask[idx + 2] > 0 {
                    0
                } else {
                    255
                }
            } else {
                255
            };
            img.put_pixel(x, y, Rgba([r, g, b, a]));
        }
    }
    img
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
    } else if lower.ends_with(".bmp") {
        "image/bmp"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else {
        return None;
    };

    let bytes = std::fs::read(path).ok()?;
    Some(format!("data:{};base64,{}", mime, BASE64.encode(&bytes)))
}

fn extract_shell_icon(file_path: &str) -> Result<String, String> {
    type FnSHGetFileInfoW = unsafe extern "system" fn(
        psz_path: *const u16,
        dw_file_attributes: u32,
        psfi: *mut SHFILEINFOW,
        cb_file_info: u32,
        u_flags: u32,
    ) -> usize;

    let path_wide: Vec<u16> = OsStr::new(file_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let shell32: HMODULE = LoadLibraryA(b"shell32.dll\0".as_ptr());
        if shell32.is_null() {
            return Err("Failed to load shell32.dll".to_string());
        }
        let proc = GetProcAddress(shell32, b"SHGetFileInfoW\0".as_ptr());
        if proc.is_none() {
            return Err("Failed to find SHGetFileInfoW".to_string());
        }
        let sh_get_file_info: FnSHGetFileInfoW = std::mem::transmute(proc.unwrap());

        let mut shfi: SHFILEINFOW = std::mem::zeroed();
        let result = sh_get_file_info(
            path_wide.as_ptr(),
            0,
            &mut shfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );

        if result == 0 || shfi.hIcon.is_null() {
            return Err("SHGetFileInfoW failed".to_string());
        }

        let hicon = shfi.hIcon;
        let mut icon_info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(hicon, &mut icon_info) == 0 {
            DestroyIcon(hicon);
            return Err("GetIconInfo failed".to_string());
        }

        let hbm_color = if !icon_info.hbmColor.is_null() {
            icon_info.hbmColor
        } else {
            icon_info.hbmMask
        };

        let width = 32;
        let height = 32;
        let mut bmi: BITMAPINFOHEADER = std::mem::zeroed();
        bmi.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.biWidth = width;
        bmi.biHeight = -height;
        bmi.biPlanes = 1;
        bmi.biBitCount = 32;
        bmi.biCompression = BI_RGB;

        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        let mut buffer: Vec<u8> = vec![0; (width * height * 4) as usize];

        let old_obj = SelectObject(hdc, hbm_color as *mut _);
        GetDIBits(
            hdc,
            hbm_color,
            0,
            height as u32,
            buffer.as_mut_ptr() as *mut _,
            &mut bmi as *mut _ as *mut _,
            DIB_RGB_COLORS,
        );
        SelectObject(hdc, old_obj);

        let has_alpha = buffer.chunks_exact(4).any(|p| p[3] > 0);
        let mut mask_buffer: Vec<u8> = vec![0; (width * height * 4) as usize];
        let mut has_mask_data = false;

        if !has_alpha && !icon_info.hbmMask.is_null() {
            let old_mask_obj = SelectObject(hdc, icon_info.hbmMask as *mut _);
            let mask_res = GetDIBits(
                hdc,
                icon_info.hbmMask,
                0,
                height as u32,
                mask_buffer.as_mut_ptr() as *mut _,
                &mut bmi as *mut _ as *mut _,
                DIB_RGB_COLORS,
            );
            SelectObject(hdc, old_mask_obj);
            if mask_res > 0 {
                has_mask_data = true;
            }
        }

        DeleteDC(hdc);
        if !icon_info.hbmColor.is_null() {
            DeleteObject(icon_info.hbmColor as *mut _);
        }
        if !icon_info.hbmMask.is_null() {
            DeleteObject(icon_info.hbmMask as *mut _);
        }
        DestroyIcon(hicon);

        let img = process_icon_pixels(
            width as u32,
            height as u32,
            &buffer,
            if has_mask_data {
                Some(&mask_buffer)
            } else {
                None
            },
        );

        let mut png_bytes: Vec<u8> = Vec::new();
        let mut cursor = Cursor::new(&mut png_bytes);
        img.write_to(&mut cursor, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;

        Ok(format!("data:image/png;base64,{}", BASE64.encode(&png_bytes)))
    }
}

fn resolve_lnk_file(lnk_path: &str) -> Option<ResolvedApp> {
    let path_clean = normalize_launch_path(lnk_path);
    let path_buf = Path::new(&path_clean);
    if !path_buf.exists() || !path_clean.to_lowercase().ends_with(".lnk") {
        return None;
    }

    let file_name = path_buf
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string());

    let ps_script = format!(
        "$sh = New-Object -ComObject WScript.Shell\n$s = $sh.CreateShortcut('{}')\nWrite-Output $s.TargetPath\nWrite-Output $s.Arguments",
        path_clean.replace('\'', "''")
    );
    let utf16_bytes: Vec<u8> = ps_script
        .encode_utf16()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let encoded_script = BASE64.encode(&utf16_bytes);

    let output = std::process::Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &encoded_script,
        ])
        .output();

    if let Ok(out) = output {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            let lines: Vec<&str> = text.lines().map(|l| l.trim()).collect();
            let target = lines.first().copied().unwrap_or("");
            let args = lines.get(1).copied().unwrap_or("");

            let final_target = if target.is_empty() {
                path_clean.clone()
            } else {
                target.to_string()
            };
            let final_args = if args.is_empty() {
                None
            } else {
                Some(args.to_string())
            };

            let exe_name = Path::new(&final_target)
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string());
            let app_id = Path::new(&final_target)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase());

            return Some(ResolvedApp {
                target_path: final_target,
                arguments: final_args,
                name: file_name,
                icon_path: None,
                executable_name: exe_name,
                app_id,
            });
        }
    }

    None
}

impl PlatformBackend for WindowsBackend {
    fn list_running_windows(&self) -> Result<Vec<RunningWindow>, String> {
        let mut state = EnumState {
            self_pid: std::process::id(),
            foreground_hwnd: unsafe { GetForegroundWindow() },
            windows: Vec::new(),
        };

        unsafe {
            EnumWindows(
                Some(enum_windows_proc),
                &mut state as *mut EnumState as LPARAM,
            );
        }

        Ok(state.windows)
    }

    fn focus_window(&self, window_id: &str) -> Result<(), String> {
        let hwnd_val: isize = window_id
            .trim()
            .parse()
            .map_err(|_| format!("Invalid HWND id: {}", window_id))?;
        let hwnd = hwnd_val as HWND;
        if hwnd.is_null() {
            return Err("Null HWND".to_string());
        }

        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }

            let mut target_pid: u32 = 0;
            let target_tid = GetWindowThreadProcessId(hwnd, &mut target_pid);
            if target_pid != 0 {
                AllowSetForegroundWindow(target_pid);
            }

            if SetForegroundWindow(hwnd) == 0 {
                // Fallback: temporarily attach thread input to current foreground window's thread
                let fg_hwnd = GetForegroundWindow();
                let mut fg_pid: u32 = 0;
                let fg_tid = GetWindowThreadProcessId(fg_hwnd, &mut fg_pid);
                let cur_tid = GetCurrentThreadId();

                if fg_tid != 0 && fg_tid != cur_tid {
                    AttachThreadInput(cur_tid, fg_tid, 1);
                }
                if target_tid != 0 && target_tid != cur_tid && target_tid != fg_tid {
                    AttachThreadInput(cur_tid, target_tid, 1);
                }

                BringWindowToTop(hwnd);
                SetForegroundWindow(hwnd);

                if target_tid != 0 && target_tid != cur_tid && target_tid != fg_tid {
                    AttachThreadInput(cur_tid, target_tid, 0);
                }
                if fg_tid != 0 && fg_tid != cur_tid {
                    AttachThreadInput(cur_tid, fg_tid, 0);
                }
            }
        }

        Ok(())
    }

    fn close_window(&self, window_id: &str) -> Result<(), String> {
        let hwnd_val: isize = window_id
            .trim()
            .parse()
            .map_err(|_| format!("Invalid HWND id: {}", window_id))?;
        let hwnd = hwnd_val as HWND;
        if hwnd.is_null() {
            return Err("Null HWND".to_string());
        }
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        Ok(())
    }

    fn launch_app(&self, target: &str, arguments: Option<&str>) -> Result<(), String> {
        let (clean_path, clean_args) = split_path_and_args(target, arguments);
        if clean_path.is_empty() {
            return Err("Path is empty".to_string());
        }

        std::thread::spawn(move || {
            let expanded_path = expand_windows_env_vars(&clean_path);
            let target_path = Path::new(&expanded_path);
            let working_dir_os = target_path
                .parent()
                .and_then(|p| p.to_str())
                .unwrap_or("");

            let op_wide: Vec<u16> = OsStr::new("open")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let file_wide: Vec<u16> = OsStr::new(&expanded_path)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            let expanded_args = clean_args.as_ref().map(|a| expand_windows_env_vars(a));
            let params_wide: Option<Vec<u16>> = expanded_args.as_ref().map(|args| {
                OsStr::new(args)
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect()
            });
            let dir_wide: Vec<u16> = if working_dir_os.is_empty() {
                vec![0]
            } else {
                OsStr::new(working_dir_os)
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect()
            };

            unsafe {
                let res = ShellExecuteW(
                    std::ptr::null_mut(),
                    op_wide.as_ptr(),
                    file_wide.as_ptr(),
                    params_wide.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
                    if working_dir_os.is_empty() {
                        std::ptr::null()
                    } else {
                        dir_wide.as_ptr()
                    },
                    SW_SHOWNORMAL,
                );
                if (res as usize) > 32 {
                    return;
                }
            }

            let mut cmd_start = std::process::Command::new("cmd");
            cmd_start.creation_flags(CREATE_NO_WINDOW);
            let mut cmd_args = vec![
                "/C".to_string(),
                "start".to_string(),
                "".to_string(),
                expanded_path.clone(),
            ];
            if let Some(ref args_str) = expanded_args {
                cmd_args.push(args_str.clone());
            }
            cmd_start.args(&cmd_args);
            if !working_dir_os.is_empty() {
                cmd_start.current_dir(working_dir_os);
            }
            if cmd_start.spawn().is_ok() {
                return;
            }

            let _ = open::that(&expanded_path);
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
        let expanded = expand_windows_env_vars(trimmed);
        if !Path::new(&expanded).exists() {
            return Ok(create_fallback_icon(&expanded));
        }
        if let Some(data_uri) = read_image_file_as_data_uri(&expanded) {
            return Ok(data_uri);
        }
        match extract_shell_icon(&expanded) {
            Ok(data) => Ok(data),
            Err(_) => Ok(create_fallback_icon(&expanded)),
        }
    }

    fn resolve_item(&self, raw_path: &str) -> ResolvedApp {
        if let Some(resolved) = resolve_lnk_file(raw_path) {
            return resolved;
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
        let app_id = name.as_ref().map(|s| s.to_lowercase());

        ResolvedApp {
            target_path: target,
            arguments: args,
            name,
            icon_path: None,
            executable_name,
            app_id,
        }
    }

    fn center_mouse_cursor(&self) {
        unsafe {
            let width = GetSystemMetrics(SM_CXSCREEN);
            let height = GetSystemMetrics(SM_CYSCREEN);
            SetCursorPos(width / 2, height / 2);
        }
    }

    fn status(&self) -> PlatformStatus {
        PlatformStatus {
            os: "windows".to_string(),
            session: "win32".to_string(),
            supports_window_enumeration: true,
            supports_window_focus: true,
            supports_alt_tab_hook: true,
            accessibility_granted: true,
            notes: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_windows_env_vars() {
        let path = "%SystemRoot%\\System32\\cmd.exe";
        let expanded = expand_windows_env_vars(path);
        assert!(!expanded.contains("%SystemRoot%"));
        assert!(expanded.to_lowercase().contains("system32"));
    }

    #[test]
    fn test_process_icon_pixels_preserves_alpha() {
        let color_buffer: Vec<u8> = vec![
            0, 0, 0, 0,
            0, 0, 255, 255,
        ];
        let img = process_icon_pixels(2, 1, &color_buffer, None);
        assert_eq!(img.get_pixel(0, 0), &Rgba([0, 0, 0, 0]));
        assert_eq!(img.get_pixel(1, 0), &Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn test_process_icon_pixels_uses_mask_for_24bit_icon() {
        let color_buffer: Vec<u8> = vec![
            0, 0, 0, 0,
            255, 0, 0, 0,
        ];
        let mask_buffer: Vec<u8> = vec![
            255, 255, 255, 0,
            0, 0, 0, 0,
        ];
        let img = process_icon_pixels(2, 1, &color_buffer, Some(&mask_buffer));
        assert_eq!(img.get_pixel(0, 0), &Rgba([0, 0, 0, 0]));
        assert_eq!(img.get_pixel(1, 0), &Rgba([0, 0, 255, 255]));
    }
}
