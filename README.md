# TomAppSwitcher

A fast, cross-platform (Windows, macOS, Linux) static-grid application switcher and launcher built with **Tauri 2.0**, **Rust**, and vanilla web technologies (evolved from `TomLauncherV2`).

## Key Features

- **Static Spatial Grid**: Pinned apps stay in the exact same grid cell every time — build real muscle memory instead of chasing reordered `Alt+Tab` icons.
- **Switch or Launch**: Selecting a cell focuses its running window (unminimizing if needed) or launches the app if it isn't open yet.
- **Live Running Indicators**: Green running dots, active-window highlight ring, multi-window count badges, and an optional bottom strip for **non-pinned running apps** (with one-click `+` pinning).
- **Keyboard-First & Mouse-Friendly**:
  - Configurable global hotkey (default: `Alt+Space`, plus `tom-app-switcher --toggle` CLI flag for Linux Wayland compositors).
  - Per-cell **Quick Keys** (`1`–`9`, `A`–`Z`) for instant single-key switching.
  - Arrow / `Tab` spatial navigation across the grid and unpinned strip + `Enter` to activate + `Esc` (or clicking outside) to hide.
- **Frameless Always-on-Top Overlay**: Auto-hides on blur in Switch Mode, suspends auto-hide in Edit Mode or modals, and preserves DPI / monitor-off size clamping.
- **Easy Setup**: Drag-and-drop apps/shortcuts onto cells, reorder cells in Edit Mode, or click **Pick Running App** in the cell editor to auto-fill from any currently open window.
- **Cross-Platform OS Backends**:
  - **Windows**: Win32 `EnumWindows` + DWM cloaking filter + UWP `ApplicationFrameHost` resolution + reliable `SetForegroundWindow` + Shell icon extraction.
  - **macOS**: `NSWorkspace` / `CGWindowList` enumeration, `NSRunningApplication` activation, native `.app` icon extraction.
  - **Linux**: X11 EWMH (`x11rb`), Hyprland & Sway Wayland compositor adapters, `.desktop` resolution, and `--toggle` CLI support.

## Development

```bash
npm install
npm test      # Runs Rust (cargo test) + Frontend (node --test) unit tests
npm run dev   # Launches Tauri dev build
npm run build # Builds production binary / installer
```
