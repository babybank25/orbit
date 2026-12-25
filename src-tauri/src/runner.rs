use crate::config::{ActionConfig, SystemCommand};
use arboard::Clipboard;
use once_cell::sync::Lazy;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};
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

/// How long the pasted text stays on the clipboard before the old text returns.
const CLIPBOARD_RESTORE_DELAY: Duration = Duration::from_millis(400);

/// Local date and time as ("2026-12-25", "14:05").
#[cfg(target_os = "windows")]
fn local_date_time() -> (String, String) {
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (
        format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay),
        format!("{:02}:{:02}", now.wHour, now.wMinute),
    )
}

/// Replace {date}, {time} and {clipboard}. One pass, so clipboard text that
/// itself contains a variable is pasted as it is. Other braces are left alone.
fn expand_text_variables(value: &str, now: &(String, String), clipboard: &str) -> String {
    let variables = [
        ("{date}", now.0.as_str()),
        ("{time}", now.1.as_str()),
        ("{clipboard}", clipboard),
    ];
    let mut expanded = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('{') {
        expanded.push_str(&rest[..start]);
        rest = &rest[start..];
        match variables.iter().find(|(name, _)| rest.starts_with(name)) {
            Some((name, text)) => {
                expanded.push_str(text);
                rest = &rest[name.len()..];
            }
            None => {
                expanded.push('{');
                rest = &rest[1..];
            }
        }
    }
    expanded.push_str(rest);
    expanded
}

/// Windows moves the volume 2% per key press; one action moves it 10%.
const VOLUME_KEY_PRESSES: usize = 5;

#[cfg(target_os = "windows")]
fn press_media_key(vk: u16, times: usize) {
    use enigo::{Enigo, Key, KeyboardControllable};

    // Held modifiers are left alone: Windows handles these keys with any of them
    // down, and the wheel that may still be open watches the modifiers too.
    let mut enigo = Enigo::new();
    for _ in 0..times {
        enigo.key_click(Key::Raw(vk));
    }
}

#[cfg(target_os = "windows")]
fn run_system_command(command: SystemCommand) -> Result<(), String> {
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_VOLUME_DOWN,
        VK_VOLUME_MUTE, VK_VOLUME_UP,
    };

    match command {
        SystemCommand::VolumeUp => press_media_key(VK_VOLUME_UP.0, VOLUME_KEY_PRESSES),
        SystemCommand::VolumeDown => press_media_key(VK_VOLUME_DOWN.0, VOLUME_KEY_PRESSES),
        SystemCommand::VolumeMute => press_media_key(VK_VOLUME_MUTE.0, 1),
        SystemCommand::MediaPlayPause => press_media_key(VK_MEDIA_PLAY_PAUSE.0, 1),
        SystemCommand::MediaNext => press_media_key(VK_MEDIA_NEXT_TRACK.0, 1),
        SystemCommand::MediaPrevious => press_media_key(VK_MEDIA_PREV_TRACK.0, 1),
        SystemCommand::Screenshot => return run_hotkey("win+shift+s"),
        SystemCommand::LockScreen => {
            return unsafe { LockWorkStation() }.map_err(|e| format!("Lock failed: {}", e));
        }
    }
    Ok(())
}

/// Pause between the steps of a sequence, so each one meets a settled system.
const STEP_DELAY: Duration = Duration::from_millis(150);

/// Longest wait for the window of a step that opens something. It runs out when
/// that window was already in front.
const OPENED_WINDOW_TIMEOUT: Duration = Duration::from_secs(3);
/// Time a new window gets before it receives keystrokes.
const OPENED_WINDOW_SETTLE: Duration = Duration::from_millis(300);

fn run_sequence(steps: &[ActionConfig]) {
    // The window in front before the last step that opened something.
    let mut opened_over = None;
    for (index, step) in steps.iter().enumerate() {
        if index > 0 {
            std::thread::sleep(STEP_DELAY);
        }
        match step {
            ActionConfig::OpenApp { .. }
            | ActionConfig::OpenFolder { .. }
            | ActionConfig::OpenUrl { .. } => {
                opened_over = Some(crate::foreground::foreground_window_id());
            }
            // Keystrokes are meant for what was just opened, not for the old window.
            ActionConfig::Hotkey { .. } | ActionConfig::PasteText { .. } => {
                if let Some(previous) = opened_over.take() {
                    wait_for_opened_window(previous);
                }
            }
            _ => {}
        }
        run_action(step);
    }
}

fn wait_for_opened_window(previous: isize) {
    let deadline = Instant::now() + OPENED_WINDOW_TIMEOUT;
    while Instant::now() < deadline {
        let current = crate::foreground::foreground_window_id();
        if current != 0 && current != previous {
            std::thread::sleep(OPENED_WINDOW_SETTLE);
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(target_os = "windows")]
fn run_paste_text(value: &str) -> Result<(), String> {
    use enigo::{Enigo, Key, KeyboardControllable};

    let mut clipboard = Clipboard::new().map_err(|e| format!("Clipboard init failed: {}", e))?;
    // Best-effort snapshot of the current text clipboard so we can restore it
    // after pasting (non-text clipboard content cannot be preserved).
    let previous = clipboard.get_text().ok();
    let text = expand_text_variables(value, &local_date_time(), previous.as_deref().unwrap_or(""));
    clipboard
        .set_text(text)
        .map_err(|e| format!("Clipboard write failed: {}", e))?;
    // Release the clipboard handle before simulating the paste keystroke.
    drop(clipboard);

    let mut enigo = Enigo::new();
    release_held_modifiers(&mut enigo, &["ctrl".to_string()]);
    enigo.key_down(Key::Control);
    enigo.key_click(Key::V);
    enigo.key_up(Key::Control);

    // Restore the user's previous clipboard text shortly after the paste so Orbit
    // does not permanently clobber the clipboard. Best-effort; the next action
    // waits for it, or it would take the pasted text for the user's.
    if let Some(prev) = previous {
        std::thread::sleep(CLIPBOARD_RESTORE_DELAY);
        if let Ok(mut cb) = Clipboard::new() {
            let _ = cb.set_text(prev);
        }
    }

    Ok(())
}

/// One worker runs every action in order: overlapping ones would mix their
/// keystrokes and restore each other's clipboard text.
static ACTION_QUEUE: Lazy<Sender<ActionConfig>> = Lazy::new(|| {
    let (sender, receiver) = mpsc::channel::<ActionConfig>();
    std::thread::spawn(move || {
        for action in receiver {
            run_action(&action);
        }
    });
    sender
});

/// Queue an action; returns at once, so the trigger loop is never held up.
pub fn execute_action(action: &ActionConfig) {
    if ACTION_QUEUE.send(action.clone()).is_err() {
        error!("Action worker stopped");
    }
}

fn run_action(action: &ActionConfig) {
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
        ActionConfig::System { value, .. } => {
            info!("Running system command: {:?}", value);
            run_system_command(*value)
        }
        ActionConfig::Sequence { steps, .. } => {
            info!("Running {} steps", steps.len());
            run_sequence(steps);
            Ok(())
        }
        // The trigger loop opens groups as a wheel; there is nothing to run.
        ActionConfig::Group { .. } => Ok(()),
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
    fn expands_text_variables_in_one_pass() {
        let now = ("2026-12-25".to_string(), "14:05".to_string());
        assert_eq!(
            expand_text_variables("{date} {time}: {clipboard} {other} {", &now, "a {date}"),
            "2026-12-25 14:05: a {date} {other} {"
        );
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
