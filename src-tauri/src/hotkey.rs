use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Converts human-readable modifier + key strings (e.g. "Alt", "Space" or "Alt+Shift", "Z")
/// into a Tauri global-shortcut string.
pub fn parse_shortcut_str(modifier: &str, key: &str) -> String {
    let mut parts = Vec::new();
    let mod_trimmed = modifier.trim();
    if !mod_trimmed.is_empty() {
        for m in mod_trimmed.split('+') {
            let m_clean = m.trim();
            if !m_clean.is_empty() {
                let normalized_mod = match m_clean.to_uppercase().as_str() {
                    "CTRL" | "CONTROL" => "Control",
                    "ALT" | "OPTION" => "Alt",
                    "SHIFT" => "Shift",
                    "SUPER" | "META" | "CMD" | "COMMAND" | "WIN" => "Super",
                    _ => m_clean,
                };
                parts.push(normalized_mod.to_string());
            }
        }
    }

    let key_trimmed = key.trim();
    if !key_trimmed.is_empty() {
        let upper = key_trimmed.to_uppercase();
        if upper.len() == 1 {
            let ch = upper.chars().next().unwrap();
            if ch.is_ascii_alphabetic() {
                parts.push(format!("Key{}", ch));
            } else if ch.is_ascii_digit() {
                parts.push(format!("Digit{}", ch));
            } else {
                let sym = match ch {
                    '`' | '~' => "Backquote",
                    '-' | '_' => "Minus",
                    '=' | '+' => "Equal",
                    '[' | '{' => "BracketLeft",
                    ']' | '}' => "BracketRight",
                    '\\' | '|' => "Backslash",
                    ';' | ':' => "Semicolon",
                    '\'' | '"' => "Quote",
                    ',' | '<' => "Comma",
                    '.' | '>' => "Period",
                    '/' | '?' => "Slash",
                    _ => key_trimmed,
                };
                parts.push(sym.to_string());
            }
        } else {
            let mapped = match upper.as_str() {
                "SPACE" | "SPACEBAR" => "Space".to_string(),
                "TAB" => "Tab".to_string(),
                "BACKQUOTE" | "GRAVE" | "TILDE" => "Backquote".to_string(),
                "ESC" | "ESCAPE" => "Escape".to_string(),
                "ENTER" | "RETURN" => "Enter".to_string(),
                "BACKSPACE" => "Backspace".to_string(),
                "DELETE" | "DEL" => "Delete".to_string(),
                "INSERT" | "INS" => "Insert".to_string(),
                "HOME" => "Home".to_string(),
                "END" => "End".to_string(),
                "PAGEUP" => "PageUp".to_string(),
                "PAGEDOWN" => "PageDown".to_string(),
                "ARROWUP" | "UP" => "ArrowUp".to_string(),
                "ARROWDOWN" | "DOWN" => "ArrowDown".to_string(),
                "ARROWLEFT" | "LEFT" => "ArrowLeft".to_string(),
                "ARROWRIGHT" | "RIGHT" => "ArrowRight".to_string(),
                "MINUS" => "Minus".to_string(),
                "EQUAL" => "Equal".to_string(),
                "BRACKETLEFT" => "BracketLeft".to_string(),
                "BRACKETRIGHT" => "BracketRight".to_string(),
                "BACKSLASH" => "Backslash".to_string(),
                "SEMICOLON" => "Semicolon".to_string(),
                "QUOTE" => "Quote".to_string(),
                "COMMA" => "Comma".to_string(),
                "PERIOD" => "Period".to_string(),
                "SLASH" => "Slash".to_string(),
                "CAPSLOCK" => "CapsLock".to_string(),
                _ if upper.starts_with("KEY") && upper.len() == 4 => {
                    format!("Key{}", &upper[3..])
                }
                _ if upper.starts_with("DIGIT") && upper.len() == 6 => {
                    format!("Digit{}", &upper[5..])
                }
                _ if upper.starts_with('F') && upper[1..].chars().all(|c| c.is_ascii_digit()) => {
                    upper
                }
                _ => key_trimmed.to_string(),
            };
            parts.push(mapped);
        }
    }

    parts.join("+")
}

/// Temporarily unregisters all global shortcuts (e.g., while recording a new hotkey in Settings).
pub fn suspend_hotkey(app: &tauri::AppHandle) {
    let _ = app.global_shortcut().unregister_all();
}

/// Registers the active global hotkey and returns a descriptive error if the shortcut
/// is invalid or rejected by the OS (e.g., reserved or already claimed by another app).
pub fn register_hotkey(
    app: &tauri::AppHandle,
    modifier_str: &str,
    key_str: &str,
) -> Result<String, String> {
    let hotkey_str = parse_shortcut_str(modifier_str, key_str);
    let display_str = if modifier_str.trim().is_empty() {
        key_str.trim().to_string()
    } else {
        format!("{}+{}", modifier_str.trim(), key_str.trim())
    };
    println!("[Global Shortcut] Registering hotkey: '{}'", hotkey_str);

    let _ = app.global_shortcut().unregister_all();

    if hotkey_str.is_empty() {
        return Err("Hotkey cannot be empty.".to_string());
    }

    let shortcut = hotkey_str.parse::<Shortcut>().map_err(|_| {
        format!(
            "Invalid hotkey '{}'. Try a combination like Alt+Space or Ctrl+Shift+Q.",
            display_str
        )
    })?;

    app.global_shortcut()
        .on_shortcut(shortcut, move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                crate::toggle_switcher(app);
            }
        })
        .map_err(|e| {
            format!(
                "Could not register '{}': shortcut is reserved by the OS or already in use ({}).",
                display_str, e
            )
        })?;

    Ok(hotkey_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_shortcut_str_variants() {
        assert_eq!(parse_shortcut_str("Alt", "Space"), "Alt+Space");
        assert_eq!(parse_shortcut_str("Alt+Shift", "Z"), "Alt+Shift+KeyZ");
        assert_eq!(parse_shortcut_str("Ctrl+Shift", "x"), "Control+Shift+KeyX");
        assert_eq!(parse_shortcut_str("Alt", "1"), "Alt+Digit1");
        assert_eq!(parse_shortcut_str("Alt", "Backquote"), "Alt+Backquote");
        assert_eq!(parse_shortcut_str("Alt", "`"), "Alt+Backquote");
        assert_eq!(parse_shortcut_str("Alt", "F1"), "Alt+F1");
        assert_eq!(parse_shortcut_str("Super+Alt", "BracketLeft"), "Super+Alt+BracketLeft");
    }
}
