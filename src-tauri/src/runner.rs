use crate::config::ActionConfig;
use arboard::Clipboard;
use tracing::{error, info};

#[derive(Debug, PartialEq, Eq)]
struct ParsedHotkey {
    modifiers: Vec<String>,
    key: String,
}

fn parse_hotkey(input: &str) -> Result<ParsedHotkey, String> {
    let tokens: Vec<String> = input
        .split('+')
        .map(|part| part.trim().to_ascii_lowercase())
        .filter(|part| !part.is_empty())
        .collect();

    if tokens.is_empty() {
        return Err("Hotkey cannot be empty".to_string());
    }

    let mut modifiers = Vec::new();
    let mut key = None;
    for token in tokens {
        match token.as_str() {
            "ctrl" | "alt" | "shift" | "win" => modifiers.push(token),
            _ => {
                if key.is_some() {
                    return Err("Hotkey must contain exactly one main key".to_string());
                }
                key = Some(token);
            }
        }
    }

    let key = key.ok_or_else(|| "Hotkey must contain a main key".to_string())?;
    Ok(ParsedHotkey { modifiers, key })
}

#[cfg(target_os = "windows")]
pub(crate) fn validate_hotkey_value(value: &str) -> Result<(), String> {
    let parsed = parse_hotkey(value)?;
    let _: Vec<_> = parsed
        .modifiers
        .iter()
        .map(|token| parse_modifier(token))
        .collect::<Result<_, _>>()?;
    let _ = parse_enigo_key(&parsed.key)?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn validate_hotkey_value(_value: &str) -> Result<(), String> {
    Err("Hotkey action is only implemented on Windows".to_string())
}

#[cfg(target_os = "windows")]
fn parse_enigo_key(token: &str) -> Result<enigo::Key, String> {
    use enigo::Key;

    let key = match token {
        "a" => Key::A,
        "b" => Key::B,
        "c" => Key::C,
        "d" => Key::D,
        "e" => Key::E,
        "f" => Key::F,
        "g" => Key::G,
        "h" => Key::H,
        "i" => Key::I,
        "j" => Key::J,
        "k" => Key::K,
        "l" => Key::L,
        "m" => Key::M,
        "n" => Key::N,
        "o" => Key::O,
        "p" => Key::P,
        "q" => Key::Q,
        "r" => Key::R,
        "s" => Key::S,
        "t" => Key::T,
        "u" => Key::U,
        "v" => Key::V,
        "w" => Key::W,
        "x" => Key::X,
        "y" => Key::Y,
        "z" => Key::Z,
        "0" => Key::Num0,
        "1" => Key::Num1,
        "2" => Key::Num2,
        "3" => Key::Num3,
        "4" => Key::Num4,
        "5" => Key::Num5,
        "6" => Key::Num6,
        "7" => Key::Num7,
        "8" => Key::Num8,
        "9" => Key::Num9,
        "enter" => Key::Return,
        "tab" => Key::Tab,
        "escape" | "esc" => Key::Escape,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "insert" => Key::Insert,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        _ => return Err(format!("Unsupported key: {}", token)),
    };

    Ok(key)
}

#[cfg(target_os = "windows")]
fn parse_modifier(token: &str) -> Result<enigo::Key, String> {
    use enigo::Key;

    match token {
        "ctrl" => Ok(Key::Control),
        "alt" => Ok(Key::Alt),
        "shift" => Ok(Key::Shift),
        "win" => Ok(Key::Meta),
        _ => Err(format!("Unsupported modifier: {}", token)),
    }
}

/// Expand `%NAME%` environment references so configs stay portable between
/// machines. Unknown names are left as typed.
fn expand_env_vars(value: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut expanded = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('%') {
        expanded.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let resolved = after
            .find('%')
            .and_then(|end| lookup(&after[..end]).map(|found| (found, end)));
        match resolved {
            Some((found, end)) => {
                expanded.push_str(&found);
                rest = &after[end + 1..];
            }
            None => {
                expanded.push('%');
                rest = after;
            }
        }
    }
    expanded.push_str(rest);
    expanded
}

/// Modifier keys the user still holds (often the trigger itself) that are not
/// part of the hotkey and would turn it into a different one.
fn modifiers_to_release(wanted: &[String], is_down: impl Fn(u16) -> bool) -> Vec<u16> {
    // Left and right virtual keys of each modifier.
    const KEYS: [(&str, [u16; 2]); 4] = [
        ("ctrl", [0xA2, 0xA3]),
        ("alt", [0xA4, 0xA5]),
        ("shift", [0xA0, 0xA1]),
        ("win", [0x5B, 0x5C]),
    ];
    KEYS.iter()
        .filter(|(name, _)| !wanted.iter().any(|token| token == name))
        .flat_map(|(_, keys)| *keys)
        .filter(|vk| is_down(*vk))
        .collect()
}

#[cfg(target_os = "windows")]
fn release_held_modifiers(enigo: &mut enigo::Enigo, wanted: &[String]) {
    use enigo::{Key, KeyboardControllable};
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

    let is_down = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 };
    for vk in modifiers_to_release(wanted, is_down) {
        enigo.key_up(Key::Raw(vk));
    }
}

fn run_open_target(value: &str) -> Result<(), String> {
    open::that(value).map_err(|e| format!("Open failed for {}: {}", value, e))
}

#[cfg(target_os = "windows")]
fn run_hotkey(value: &str) -> Result<(), String> {
    use enigo::{Enigo, KeyboardControllable};

    validate_hotkey_value(value)?;
    let parsed = parse_hotkey(value)?;
    let modifiers: Vec<_> = parsed
        .modifiers
        .iter()
        .map(|token| parse_modifier(token))
        .collect::<Result<_, _>>()?;
    let key = parse_enigo_key(&parsed.key)?;

    let mut enigo = Enigo::new();
    release_held_modifiers(&mut enigo, &parsed.modifiers);
    for modifier in &modifiers {
        enigo.key_down(*modifier);
    }

    enigo.key_click(key);
    let action_result = Ok(());

    for modifier in modifiers.iter().rev() {
        enigo.key_up(*modifier);
    }

    action_result
}

#[cfg(target_os = "windows")]
fn run_paste_text(value: &str) -> Result<(), String> {
    use enigo::{Enigo, Key, KeyboardControllable};

    let mut clipboard = Clipboard::new().map_err(|e| format!("Clipboard init failed: {}", e))?;
    // Best-effort snapshot of the current text clipboard so we can restore it
    // after pasting (non-text clipboard content cannot be preserved).
    let previous = clipboard.get_text().ok();
    clipboard
        .set_text(value)
        .map_err(|e| format!("Clipboard write failed: {}", e))?;
    // Release the clipboard handle before simulating the paste keystroke.
    drop(clipboard);

    let mut enigo = Enigo::new();
    release_held_modifiers(&mut enigo, &["ctrl".to_string()]);
    enigo.key_down(Key::Control);
    enigo.key_click(Key::V);
    enigo.key_up(Key::Control);

    // Restore the user's previous clipboard text shortly after the paste so Orbit
    // does not permanently clobber the clipboard. Best-effort and non-blocking.
    if let Some(prev) = previous {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            if let Ok(mut cb) = Clipboard::new() {
                let _ = cb.set_text(prev);
            }
        });
    }

    Ok(())
}

pub fn execute_action(action: &ActionConfig) {
    let result = match action {
        // URLs are opened verbatim: `%` there is percent-encoding.
        ActionConfig::OpenUrl { value, .. } => run_open_target(value),
        ActionConfig::OpenApp { value, .. } | ActionConfig::OpenFolder { value, .. } => {
            run_open_target(&expand_env_vars(value, |name| std::env::var(name).ok()))
        }
        ActionConfig::Hotkey { value, .. } => {
            info!("Executing hotkey: {}", value);
            #[cfg(target_os = "windows")]
            {
                run_hotkey(value)
            }
            #[cfg(not(target_os = "windows"))]
            {
                Err("Hotkey action is only implemented on Windows".to_string())
            }
        }
        ActionConfig::PasteText { value, .. } => {
            info!("Pasting configured text via clipboard overwrite");
            #[cfg(target_os = "windows")]
            {
                run_paste_text(value)
            }
            #[cfg(not(target_os = "windows"))]
            {
                Err("Paste text action is only implemented on Windows".to_string())
            }
        }
    };

    if let Err(e) = result {
        error!("Action execution failed: {}", e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hotkey_tokens_consistently() {
        let parsed = parse_hotkey("ctrl+shift+p").unwrap();

        assert_eq!(parsed.modifiers, vec!["ctrl", "shift"]);
        assert_eq!(parsed.key, "p");
    }

    #[test]
    fn hotkey_releases_held_modifiers_it_does_not_use() {
        let ctrl = vec!["ctrl".to_string()];
        // Left Alt is still held from the trigger; left Ctrl belongs to the hotkey.
        let held = |vk: u16| vk == 0xA4 || vk == 0xA2;
        assert_eq!(modifiers_to_release(&ctrl, held), vec![0xA4]);
        assert!(modifiers_to_release(&ctrl, |_| false).is_empty());
    }

    #[test]
    fn expands_known_env_vars_and_keeps_the_rest() {
        let lookup = |name: &str| (name == "USERPROFILE").then(|| "C:\\Users\\me".to_string());

        assert_eq!(
            expand_env_vars("%USERPROFILE%\\Downloads", lookup),
            "C:\\Users\\me\\Downloads"
        );
        assert_eq!(expand_env_vars("100% %USERPROFILE%", lookup), "100% C:\\Users\\me");
        assert_eq!(expand_env_vars("%NOPE%\\x", lookup), "%NOPE%\\x");
        assert_eq!(expand_env_vars("notepad.exe", lookup), "notepad.exe");
    }

    #[test]
    fn parses_hotkey_invalid_cases() {
        assert!(parse_hotkey("").is_err());
        assert!(parse_hotkey("ctrl+shift").is_err());
        assert!(parse_hotkey("ctrl+shift+p+a").is_err());
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn test_parse_enigo_key() {
        assert_eq!(parse_enigo_key("a").unwrap(), enigo::Key::A);
        assert_eq!(parse_enigo_key("enter").unwrap(), enigo::Key::Return);
        assert_eq!(parse_enigo_key("home").unwrap(), enigo::Key::Home);
        assert_eq!(parse_enigo_key("pagedown").unwrap(), enigo::Key::PageDown);
        assert!(parse_enigo_key("invalidkey").is_err());
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn test_parse_modifier() {
        assert_eq!(parse_modifier("ctrl").unwrap(), enigo::Key::Control);
        assert_eq!(parse_modifier("alt").unwrap(), enigo::Key::Alt);
        assert!(parse_modifier("invalidmod").is_err());
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn validates_hotkey_values_against_runtime_parser() {
        assert!(validate_hotkey_value("ctrl+home").is_ok());
        assert!(validate_hotkey_value("ctrl+invalidkey").is_err());
    }
}
