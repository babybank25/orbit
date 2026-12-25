use once_cell::sync::{Lazy, OnceCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use tracing::{error, info};

use crate::app::append_runtime_trace;
use crate::config::{
    ActivationModifierKey, ActivationModifierMouse, ActivationMouseButton, ActivationMouseCombo,
    ActivationTriggerType, AppConfig, TriggerType,
};
use crate::input::{MouseButton, MouseEvent, MouseEventKind, Point, SwallowedInputs};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LBUTTON, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_MBUTTON, VK_MENU,
    VK_RBUTTON, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_SHIFT, VK_XBUTTON1, VK_XBUTTON2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
    PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT,
    MSG, MSLLHOOKSTRUCT, SM_SWAPBUTTON, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

#[derive(Debug, Clone, Copy)]
pub enum HookEvent {
    Mouse(MouseEvent),
    ActivationStart { origin: Point },
    ActivationEnd,
    /// Explicit close request while the overlay is visible: Esc, or an Alt tap
    /// in toggle mode.
    Dismiss,
}

#[derive(Debug, Clone, Copy)]
struct RuntimeTriggerConfig {
    toggle_mode: bool,
    trigger_type: ActivationTriggerType,
    mouse_combo: ActivationMouseCombo,
    modifier_mouse: ActivationModifierMouse,
    shortcut: ShortcutConfig,
}

#[derive(Debug, Clone, Copy, Default)]
struct ShortcutConfig {
    modifiers: u8,
    key_vk: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShortcutEventDecision {
    StartActivation,
    EndActivation,
    BlockEvent,
    PassThrough,
}

static INPUT_SENDER: OnceCell<Sender<HookEvent>> = OnceCell::new();
static OVERLAY_ACTIVE: AtomicBool = AtomicBool::new(false);
static ACTIVATION_ACTIVE: AtomicBool = AtomicBool::new(false);
static HOOK_ENABLED: AtomicBool = AtomicBool::new(true);
static HOOK_TID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static RUNTIME_TRIGGER_CONFIG: Lazy<Mutex<RuntimeTriggerConfig>> = Lazy::new(|| {
    Mutex::new(RuntimeTriggerConfig {
        toggle_mode: false,
        trigger_type: ActivationTriggerType::MouseCombo,
        mouse_combo: ActivationMouseCombo::LeftRightClick,
        modifier_mouse: ActivationModifierMouse {
            modifier: ActivationModifierKey::Ctrl,
            mouse_button: ActivationMouseButton::RightClick,
        },
        shortcut: ShortcutConfig {
            modifiers: modifier_mask_for(&["ctrl"]),
            key_vk: vk_for_token("space").unwrap_or(0),
        },
    })
});
static SWALLOWED: Mutex<SwallowedInputs> = Mutex::new(SwallowedInputs::new());
static LAST_RIGHT_DOWN_MS: Lazy<Mutex<Option<u64>>> = Lazy::new(|| Mutex::new(None));

static LEFT_DOWN: AtomicBool = AtomicBool::new(false);
static RIGHT_DOWN: AtomicBool = AtomicBool::new(false);
static COMBO_CONSUMED: AtomicBool = AtomicBool::new(false);
/// Alt went down while a toggled wheel was open and nothing else was pressed since.
static ALT_TAP_ARMED: AtomicBool = AtomicBool::new(false);

const MOD_CTRL: u8 = 0b001;
const MOD_ALT: u8 = 0b010;
const MOD_SHIFT: u8 = 0b100;
/// Modifier bit with its left and right virtual keys.
const MODIFIER_KEYS: [(u8, [u32; 2]); 3] = [
    (MOD_CTRL, [VK_LCONTROL.0 as u32, VK_RCONTROL.0 as u32]),
    (MOD_ALT, [VK_LMENU.0 as u32, VK_RMENU.0 as u32]),
    (MOD_SHIFT, [VK_LSHIFT.0 as u32, VK_RSHIFT.0 as u32]),
];
const DOUBLE_CLICK_THRESHOLD_MS: u64 = 300;

pub fn apply_trigger_config(config: &AppConfig) {
    let shortcut = parse_shortcut_config(&config.activation_shortcut).unwrap_or(ShortcutConfig {
        modifiers: modifier_mask_for(&["ctrl"]),
        key_vk: vk_for_token("space").unwrap_or(0),
    });
    if let Ok(mut guard) = RUNTIME_TRIGGER_CONFIG.lock() {
        *guard = RuntimeTriggerConfig {
            toggle_mode: config.trigger.trigger_type == TriggerType::Toggle,
            trigger_type: config.activation_trigger_type,
            mouse_combo: config.activation_mouse_combo,
            modifier_mouse: config.activation_modifier_mouse,
            shortcut,
        };
    }
    append_runtime_trace("hook.config.updated");
}

pub fn set_overlay_active(active: bool) {
    OVERLAY_ACTIVE.store(active, Ordering::Relaxed);
}

/// Enable or disable (pause) the input hook at runtime without uninstalling it.
/// While disabled the hook passes every event through untouched: no activation
/// is started and no events are blocked. Disabling also drops any in-progress
/// capture so re-enabling starts from a clean state.
pub fn set_hook_enabled(enabled: bool) {
    HOOK_ENABLED.store(enabled, Ordering::Relaxed);
    if !enabled {
        OVERLAY_ACTIVE.store(false, Ordering::Relaxed);
        ACTIVATION_ACTIVE.store(false, Ordering::Relaxed);
        reset_mouse_states();
    }
    append_runtime_trace(if enabled {
        "hook.enabled"
    } else {
        "hook.disabled"
    });
}

pub fn is_hook_enabled() -> bool {
    HOOK_ENABLED.load(Ordering::Relaxed)
}

/// Flip the enabled state and return the new value.
pub fn toggle_hook_enabled() -> bool {
    let next = !HOOK_ENABLED.load(Ordering::Relaxed);
    set_hook_enabled(next);
    next
}

pub fn is_hook_active() -> bool {
    HOOK_TID.load(Ordering::Relaxed) != 0
}

pub fn clear_trigger_capture() {
    ACTIVATION_ACTIVE.store(false, Ordering::Relaxed);
}

pub fn reset_mouse_states() {
    LEFT_DOWN.store(false, Ordering::Relaxed);
    RIGHT_DOWN.store(false, Ordering::Relaxed);
    COMBO_CONSUMED.store(false, Ordering::Relaxed);
}

pub fn stop_hook() {
    let tid = HOOK_TID.load(Ordering::Relaxed);
    if tid != 0 {
        let _ = unsafe { PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

pub fn start_mouse_hook(sender: Sender<HookEvent>) {
    let _ = INPUT_SENDER.set(sender);
    thread::Builder::new()
        .name("orbit-input-hook".to_string())
        .spawn(|| unsafe {
            let tid = windows::Win32::System::Threading::GetCurrentThreadId();

            let hmodule = GetModuleHandleW(None).unwrap_or_default();
            let mouse_hook =
                match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), HINSTANCE(hmodule.0), 0) {
                    Ok(hook) => hook,
                    Err(e) => {
                        error!("Failed to set mouse hook: {:?}", e);
                        append_runtime_trace(&format!("hook.mouse.install.err {:?}", e));
                        return;
                    }
                };
            let keyboard_hook = match SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard_proc),
                HINSTANCE(hmodule.0),
                0,
            ) {
                Ok(hook) => hook,
                Err(e) => {
                    let _ = UnhookWindowsHookEx(mouse_hook);
                    error!("Failed to set keyboard hook: {:?}", e);
                    append_runtime_trace(&format!("hook.keyboard.install.err {:?}", e));
                    return;
                }
            };

            HOOK_TID.store(tid, Ordering::Relaxed);
            info!("Input hooks installed (tid={})", tid);
            append_runtime_trace(&format!("hook.install.ok tid={}", tid));

            let mut msg = MSG::default();
            loop {
                let result = GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0);
                if result.0 <= 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = UnhookWindowsHookEx(mouse_hook);
            let _ = UnhookWindowsHookEx(keyboard_hook);
            HOOK_TID.store(0, Ordering::Relaxed);
            info!("Input hooks removed");
        })
        .expect("Failed to spawn hook thread");
}

fn current_runtime_trigger_config() -> RuntimeTriggerConfig {
    RUNTIME_TRIGGER_CONFIG
        .lock()
        .map(|guard| *guard)
        .unwrap_or(RuntimeTriggerConfig {
            toggle_mode: false,
            trigger_type: ActivationTriggerType::MouseCombo,
            mouse_combo: ActivationMouseCombo::LeftRightClick,
            modifier_mouse: ActivationModifierMouse {
                modifier: ActivationModifierKey::Ctrl,
                mouse_button: ActivationMouseButton::RightClick,
            },
            shortcut: ShortcutConfig::default(),
        })
}

fn send_hook_event(event: HookEvent) {
    if let Some(sender) = INPUT_SENDER.get() {
        let _ = sender.send(event);
    }
}

/// Modifiers held once the given key event has taken effect. Inside a low-level
/// hook the system key state still describes the moment before the event.
fn modifiers_mask_after(event: Option<(u32, bool)>, is_down: impl Fn(u32) -> bool) -> u8 {
    let mut mask = 0;
    for (bit, keys) in MODIFIER_KEYS {
        let held = keys.iter().any(|vk| match event {
            Some((event_vk, pressed)) if event_vk == *vk => pressed,
            _ => is_down(*vk),
        });
        if held {
            mask |= bit;
        }
    }
    mask
}

/// Modifier + Mouse also starts when the button is pressed first: a fresh press
/// of the modifier completes the pair.
fn modifier_press_completes_pair(
    is_modifier: bool,
    is_key_down: bool,
    already_down: bool,
    button_held: bool,
    activation_active: bool,
    overlay_active: bool,
) -> bool {
    is_modifier
        && is_key_down
        && !already_down
        && button_held
        && !activation_active
        && !overlay_active
}

fn swallowed_inputs() -> MutexGuard<'static, SwallowedInputs> {
    SWALLOWED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Physically held, including keys the hook has hidden from the system.
fn key_is_held(vk: u32) -> bool {
    swallowed_inputs().is_key_swallowed(vk) || unsafe { key_is_down(vk as i32) }
}

/// Whether the system saw this button go down and not up yet. GetAsyncKeyState
/// reports physical buttons, so honour the "switch primary button" setting.
fn mouse_button_is_down(button: MouseButton) -> bool {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let vk = match button {
        MouseButton::Left if swapped => VK_RBUTTON,
        MouseButton::Right if swapped => VK_LBUTTON,
        MouseButton::Left => VK_LBUTTON,
        MouseButton::Right => VK_RBUTTON,
        MouseButton::Middle => VK_MBUTTON,
        MouseButton::X1 => VK_XBUTTON1,
        MouseButton::X2 => VK_XBUTTON2,
    };
    unsafe { key_is_down(vk.0 as i32) }
}

unsafe fn key_is_down(vk: i32) -> bool {
    (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
}

fn emit_activation_start_from_point(pt: POINT) {
    ACTIVATION_ACTIVE.store(true, Ordering::Relaxed);
    append_runtime_trace(&format!("hook.activation.start {},{}", pt.x, pt.y));
    send_hook_event(HookEvent::ActivationStart {
        origin: Point { x: pt.x, y: pt.y },
    });
}

fn emit_activation_start_from_cursor() {
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_ok() {
        emit_activation_start_from_point(pt);
    }
}

fn emit_activation_end() {
    if ACTIVATION_ACTIVE.swap(false, Ordering::Relaxed) {
        append_runtime_trace("hook.activation.end");
        send_hook_event(HookEvent::ActivationEnd);
    }
}

fn parse_shortcut_config(raw: &str) -> Option<ShortcutConfig> {
    let tokens: Vec<_> = raw
        .split('+')
        .map(|part| part.trim().to_ascii_lowercase())
        .filter(|part| !part.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }
    let mut modifier_tokens = Vec::new();
    let mut key_token = None;
    for token in tokens {
        match token.as_str() {
            "ctrl" | "alt" | "shift" => modifier_tokens.push(token),
            _ if key_token.is_none() => key_token = Some(token),
            _ => return None,
        }
    }
    let key_vk = vk_for_token(key_token.as_deref()?)?;
    Some(ShortcutConfig {
        modifiers: modifier_mask_for(
            &modifier_tokens
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        ),
        key_vk,
    })
}

fn modifier_mask_for(tokens: &[&str]) -> u8 {
    let mut mask = 0;
    for token in tokens {
        match *token {
            "ctrl" => mask |= MOD_CTRL,
            "alt" => mask |= MOD_ALT,
            "shift" => mask |= MOD_SHIFT,
            _ => {}
        }
    }
    mask
}

fn vk_for_token(token: &str) -> Option<u32> {
    match token {
        "space" => Some(0x20),
        "tab" => Some(0x09),
        "enter" => Some(0x0D),
        "escape" | "esc" => Some(0x1B),
        "backspace" => Some(0x08),
        "delete" => Some(0x2E),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        "insert" => Some(0x2D),
        "f1" => Some(0x70),
        "f2" => Some(0x71),
        "f3" => Some(0x72),
        "f4" => Some(0x73),
        "f5" => Some(0x74),
        "f6" => Some(0x75),
        "f7" => Some(0x76),
        "f8" => Some(0x77),
        "f9" => Some(0x78),
        "f10" => Some(0x79),
        "f11" => Some(0x7A),
        "f12" => Some(0x7B),
        other if other.len() == 1 => {
            let ch = other.chars().next()?.to_ascii_uppercase();
            if ch.is_ascii_alphanumeric() {
                Some(ch as u32)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn mouse_button_from_event(msg_id: u32, ms: &MSLLHOOKSTRUCT) -> Option<(MouseButton, bool)> {
    match msg_id {
        WM_LBUTTONDOWN => Some((MouseButton::Left, true)),
        WM_LBUTTONUP => Some((MouseButton::Left, false)),
        WM_RBUTTONDOWN => Some((MouseButton::Right, true)),
        WM_RBUTTONUP => Some((MouseButton::Right, false)),
        WM_MBUTTONDOWN => Some((MouseButton::Middle, true)),
        WM_MBUTTONUP => Some((MouseButton::Middle, false)),
        WM_XBUTTONDOWN => {
            let button = if hiword(ms.mouseData) == 1 {
                MouseButton::X1
            } else {
                MouseButton::X2
            };
            Some((button, true))
        }
        WM_XBUTTONUP => {
            let button = if hiword(ms.mouseData) == 1 {
                MouseButton::X1
            } else {
                MouseButton::X2
            };
            Some((button, false))
        }
        _ => None,
    }
}

fn matches_modifier_button(
    config: ActivationModifierMouse,
    modifiers_mask: u8,
    button: MouseButton,
) -> bool {
    let required_modifier = match config.modifier {
        ActivationModifierKey::Ctrl => MOD_CTRL,
        ActivationModifierKey::Alt => MOD_ALT,
        ActivationModifierKey::Shift => MOD_SHIFT,
    };
    modifiers_mask & required_modifier != 0 && button == configured_modifier_mouse_button(config)
}

fn configured_modifier_mouse_button(config: ActivationModifierMouse) -> MouseButton {
    match config.mouse_button {
        ActivationMouseButton::LeftClick => MouseButton::Left,
        ActivationMouseButton::RightClick => MouseButton::Right,
        ActivationMouseButton::MiddleClick => MouseButton::Middle,
        ActivationMouseButton::MouseButton4 => MouseButton::X1,
        ActivationMouseButton::MouseButton5 => MouseButton::X2,
    }
}

fn is_configured_modifier_key(config: ActivationModifierKey, vk: u32) -> bool {
    match config {
        ActivationModifierKey::Ctrl => {
            vk == VK_CONTROL.0 as u32 || vk == VK_LCONTROL.0 as u32 || vk == VK_RCONTROL.0 as u32
        }
        ActivationModifierKey::Alt => {
            vk == VK_MENU.0 as u32 || vk == VK_LMENU.0 as u32 || vk == VK_RMENU.0 as u32
        }
        ActivationModifierKey::Shift => {
            vk == VK_SHIFT.0 as u32 || vk == VK_LSHIFT.0 as u32 || vk == VK_RSHIFT.0 as u32
        }
    }
}

/// A low-level hook reports where a move would go, which can be past the edge of
/// the screen. `monitor` is left, top, right, bottom.
fn clamp_to_monitor(at: (i32, i32), monitor: (i32, i32, i32, i32)) -> (i32, i32) {
    let (left, top, right, bottom) = monitor;
    (at.0.clamp(left, right - 1), at.1.clamp(top, bottom - 1))
}

/// Where the cursor ends up after a move to `pt`.
fn position_on_screen(pt: POINT) -> (i32, i32) {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let known = unsafe { GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut info) };
    if !known.as_bool() {
        return (pt.x, pt.y);
    }
    let RECT { left, top, right, bottom } = info.rcMonitor;
    clamp_to_monitor((pt.x, pt.y), (left, top, right, bottom))
}

fn hiword(value: u32) -> u32 {
    (value >> 16) & 0xFFFF
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MouseEventDecision {
    StartActivation,
    EndActivation,
    BlockEvent,
    PassThrough,
}

#[cfg(test)]
pub(crate) fn decide_mouse_button_event(
    is_down: bool,
    is_matching_trigger: bool,
    activation_active: bool,
    overlay_active: bool,
) -> MouseEventDecision {
    if is_matching_trigger {
        if is_down && !activation_active {
            return MouseEventDecision::StartActivation;
        } else if !is_down && activation_active {
            return MouseEventDecision::EndActivation;
        }
    }

    if (overlay_active || activation_active) && is_down {
        return MouseEventDecision::BlockEvent;
    }

    MouseEventDecision::PassThrough
}

const VK_ESCAPE_CODE: u32 = 0x1B;

/// Esc closes a visible overlay; the key press is swallowed.
pub(crate) fn is_dismiss_key(overlay_active: bool, vk: u32, is_key_down: bool) -> bool {
    overlay_active && is_key_down && vk == VK_ESCAPE_CODE
}

/// Tracks an Alt tap over a toggled-open wheel; returns (armed, dismiss).
/// It closes on release, not on press, so that an Alt-based trigger can still be
/// pressed again to close the wheel instead of closing and reopening it. An Alt
/// still held from opening the wheel only auto-repeats, so it never arms.
fn alt_tap_step(
    armed: bool,
    wheel_open: bool,
    is_alt: bool,
    is_key_down: bool,
    known_down: bool,
) -> (bool, bool) {
    if !wheel_open {
        (false, false)
    } else if is_key_down {
        (is_alt && !known_down, false)
    } else if is_alt {
        (false, armed)
    } else {
        (armed, false)
    }
}

/// While the overlay is visible the trigger loop hears about every press (it
/// selects or closes) and every release (it ends a held volume button).
fn button_event_to_forward(
    overlay_active: bool,
    button: MouseButton,
    is_down: bool,
) -> Option<MouseEventKind> {
    overlay_active.then_some(if is_down {
        MouseEventKind::ButtonDown(button)
    } else {
        MouseEventKind::ButtonUp(button)
    })
}

fn decide_modifier_mouse_event(
    is_down: bool,
    modifier_matches: bool,
    button_matches: bool,
    activation_active: bool,
    overlay_active: bool,
) -> MouseEventDecision {
    if button_matches {
        if is_down && modifier_matches && !activation_active {
            return MouseEventDecision::StartActivation;
        }
        if !is_down && activation_active {
            return MouseEventDecision::EndActivation;
        }
    }

    if (overlay_active || activation_active) && is_down {
        return MouseEventDecision::BlockEvent;
    }

    MouseEventDecision::PassThrough
}

fn decide_shortcut_event(
    shortcut: ShortcutConfig,
    modifiers_mask: u8,
    vk: u32,
    is_key_down: bool,
    is_key_up: bool,
    activation_active: bool,
) -> ShortcutEventDecision {
    let matches_shortcut = shortcut.key_vk != 0
        && shortcut.key_vk == vk
        && (modifiers_mask & shortcut.modifiers) == shortcut.modifiers;

    if is_key_down && matches_shortcut && !activation_active {
        return ShortcutEventDecision::StartActivation;
    }

    if activation_active {
        let shortcut_modifier_released =
            shortcut.modifiers != 0 && modifiers_mask & shortcut.modifiers != shortcut.modifiers;
        let shortcut_key_released = is_key_up && vk == shortcut.key_vk;
        if shortcut_modifier_released || shortcut_key_released {
            return ShortcutEventDecision::EndActivation;
        }
        if is_key_down
            && (matches_shortcut
                || (shortcut.modifiers != 0 && (modifiers_mask & shortcut.modifiers) != 0))
        {
            return ShortcutEventDecision::BlockEvent;
        }
    }

    ShortcutEventDecision::PassThrough
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        if (ms.flags & 1) != 0 {
            return CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam);
        }

        // Paused: pass every event through untouched (no activation, no blocking).
        if !HOOK_ENABLED.load(Ordering::Relaxed) {
            return CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam);
        }

        let msg_id = wparam.0 as u32;
        let runtime_config = current_runtime_trigger_config();
        let overlay_active = OVERLAY_ACTIVE.load(Ordering::Relaxed);
        let activation_active = ACTIVATION_ACTIVE.load(Ordering::Relaxed);

        if msg_id == WM_MOUSEMOVE {
            if overlay_active || activation_active {
                let (x, y) = position_on_screen(ms.pt);
                send_hook_event(HookEvent::Mouse(MouseEvent {
                    kind: MouseEventKind::Move,
                    x,
                    y,
                    timestamp_ms: ms.time as u64,
                    injected: false,
                }));
            }
            return CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam);
        }

        if msg_id == WM_MOUSEWHEEL && (overlay_active || activation_active) {
            // The high word is a signed distance.
            let delta = i32::from(hiword(ms.mouseData) as u16 as i16);
            send_hook_event(HookEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Wheel { delta },
                x: ms.pt.x,
                y: ms.pt.y,
                timestamp_ms: ms.time as u64,
                injected: false,
            }));
            return LRESULT(1);
        }

        if let Some((button, is_down)) = mouse_button_from_event(msg_id, ms) {
            let block = handle_mouse_button(
                ms,
                msg_id,
                button,
                is_down,
                runtime_config,
                overlay_active,
                activation_active,
            );
            if swallowed_inputs().on_button(button, is_down, block) {
                return LRESULT(1);
            }
        }
    }

    CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam)
}

/// Runs the trigger logic for a button event; returns whether a press should be
/// hidden from other apps.
fn handle_mouse_button(
    ms: &MSLLHOOKSTRUCT,
    msg_id: u32,
    button: MouseButton,
    is_down: bool,
    runtime_config: RuntimeTriggerConfig,
    overlay_active: bool,
    activation_active: bool,
) -> bool {
    if is_down {
        ALT_TAP_ARMED.store(false, Ordering::Relaxed);
    }
    if let Some(kind) = button_event_to_forward(overlay_active, button, is_down) {
        send_hook_event(HookEvent::Mouse(MouseEvent {
            kind,
            x: ms.pt.x,
            y: ms.pt.y,
            timestamp_ms: ms.time as u64,
            injected: false,
        }));
    }
    match button {
        MouseButton::Left => {
            LEFT_DOWN.store(is_down, Ordering::Relaxed);
        }
        MouseButton::Right => {
            RIGHT_DOWN.store(is_down, Ordering::Relaxed);
        }
        _ => {}
    }

    let l_down = LEFT_DOWN.load(Ordering::Relaxed);
    let r_down = RIGHT_DOWN.load(Ordering::Relaxed);

    if !l_down && !r_down {
        COMBO_CONSUMED.store(false, Ordering::Relaxed);
    }

    // While the overlay is up every press belongs to it (select or close).
    // Block it before trigger matching so a repeated trigger press cannot
    // start a fresh activation right after closing the overlay.
    if overlay_active && is_down {
        return true;
    }

    match runtime_config.trigger_type {
        ActivationTriggerType::MouseCombo => match runtime_config.mouse_combo {
            ActivationMouseCombo::LeftRightClick => {
                let left_down = LEFT_DOWN.load(Ordering::Relaxed);
                let right_down = RIGHT_DOWN.load(Ordering::Relaxed);
                let consumed = COMBO_CONSUMED.load(Ordering::Relaxed);

                if is_left_right_combo_start(msg_id) {
                    if left_down && right_down && !consumed && !activation_active {
                        info!(
                            "[Trigger] Left+Right detected. [leftDown={}, rightDown={}]",
                            left_down, right_down
                        );
                        COMBO_CONSUMED.store(true, Ordering::Relaxed);
                        emit_activation_start_from_point(ms.pt);
                        return true;
                    }
                } else if is_left_right_combo_end(msg_id) && activation_active {
                    emit_activation_end();
                    // mouse_proc decides whether the release is hidden (see SwallowedInputs)
                }
            }
            ActivationMouseCombo::MiddleMouse => {
                if button == MouseButton::Middle {
                    if is_down && !activation_active {
                        emit_activation_start_from_point(ms.pt);
                        return true;
                    } else if !is_down && activation_active {
                        emit_activation_end();
                    }
                }
            }
            ActivationMouseCombo::MouseButton4 => {
                if button == MouseButton::X1 {
                    if is_down && !activation_active {
                        emit_activation_start_from_point(ms.pt);
                        return true;
                    } else if !is_down && activation_active {
                        emit_activation_end();
                    }
                }
            }
            ActivationMouseCombo::MouseButton5 => {
                if button == MouseButton::X2 {
                    if is_down && !activation_active {
                        emit_activation_start_from_point(ms.pt);
                        return true;
                    } else if !is_down && activation_active {
                        emit_activation_end();
                    }
                }
            }
            ActivationMouseCombo::DoubleRightClick => {
                if button == MouseButton::Right && is_down {
                    let mut guard = LAST_RIGHT_DOWN_MS.lock().ok();
                    if let Some(last) = guard.as_deref_mut().and_then(|slot| slot.as_mut())
                    {
                        if ms.time as u64 - *last <= DOUBLE_CLICK_THRESHOLD_MS
                            && !activation_active
                        {
                            emit_activation_start_from_point(ms.pt);
                            **guard.as_mut().unwrap() = None;
                            return true;
                        }
                    }
                    if let Some(slot) = guard.as_deref_mut() {
                        *slot = Some(ms.time as u64);
                    }
                } else if button == MouseButton::Right && !is_down && activation_active {
                    emit_activation_end();
                }
            }
        },
        ActivationTriggerType::ModifierMouse => {
            let modifiers_mask = modifiers_mask_after(None, key_is_held);
            let button_matches =
                configured_modifier_mouse_button(runtime_config.modifier_mouse) == button;
            match decide_modifier_mouse_event(
                is_down,
                matches_modifier_button(
                    runtime_config.modifier_mouse,
                    modifiers_mask,
                    button,
                ),
                button_matches,
                activation_active,
                overlay_active,
            ) {
                MouseEventDecision::StartActivation => {
                    emit_activation_start_from_point(ms.pt);
                    return true;
                }
                MouseEventDecision::EndActivation => {
                    emit_activation_end();
                }
                MouseEventDecision::BlockEvent => {
                    return true;
                }
                MouseEventDecision::PassThrough => {}
            }
        }
        ActivationTriggerType::KeyboardShortcut => {}
    }

    is_down && (overlay_active || activation_active)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if (kb.flags.0 & 0x10) != 0 {
            return CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam);
        }
        // Paused: pass keyboard events through untouched.
        if !HOOK_ENABLED.load(Ordering::Relaxed) {
            return CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam);
        }
        let msg_id = wparam.0 as u32;
        let runtime_config = current_runtime_trigger_config();
        let is_key_down = msg_id == WM_KEYDOWN || msg_id == WM_SYSKEYDOWN;
        let is_key_up = msg_id == WM_KEYUP || msg_id == WM_SYSKEYUP;
        if !is_key_down && !is_key_up {
            return CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam);
        }

        let vk = kb.vkCode;
        let known_down = key_is_down(vk as i32);
        let block = handle_key(vk, is_key_down, known_down, runtime_config);
        if swallowed_inputs().on_key(vk, is_key_down, known_down, block) {
            return LRESULT(1);
        }
    }

    CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam)
}

/// Runs the trigger logic for a key event; returns whether a press should be
/// hidden from other apps. `known_down` is the system key state before the event.
fn handle_key(
    vk: u32,
    is_key_down: bool,
    known_down: bool,
    runtime_config: RuntimeTriggerConfig,
) -> bool {
    let is_swallowed = swallowed_inputs().is_key_swallowed(vk);
    if is_key_down && is_swallowed {
        // Auto-repeat of a press Orbit already used: it must not type into the
        // app or reopen the wheel.
        return true;
    }

    let overlay_active = OVERLAY_ACTIVE.load(Ordering::Relaxed);
    let activation_active = ACTIVATION_ACTIVE.load(Ordering::Relaxed);

    if is_dismiss_key(overlay_active, vk, is_key_down) {
        send_hook_event(HookEvent::Dismiss);
        return true;
    }

    let (armed, dismiss) = alt_tap_step(
        ALT_TAP_ARMED.load(Ordering::Relaxed),
        overlay_active && runtime_config.toggle_mode,
        is_configured_modifier_key(ActivationModifierKey::Alt, vk),
        is_key_down,
        known_down,
    );
    ALT_TAP_ARMED.store(armed, Ordering::Relaxed);
    if dismiss {
        send_hook_event(HookEvent::Dismiss);
    } else if armed && is_key_down {
        // Hidden from the app behind, where a lone Alt would focus the menu bar.
        return true;
    }

    match runtime_config.trigger_type {
        ActivationTriggerType::MouseCombo => false,
        ActivationTriggerType::ModifierMouse => {
            let modifier_mouse = runtime_config.modifier_mouse;
            let is_modifier = is_configured_modifier_key(modifier_mouse.modifier, vk);
            if modifier_press_completes_pair(
                is_modifier,
                is_key_down,
                known_down,
                mouse_button_is_down(configured_modifier_mouse_button(modifier_mouse)),
                activation_active,
                overlay_active,
            ) {
                emit_activation_start_from_cursor();
                return true;
            }
            if !is_key_down && activation_active && is_modifier {
                emit_activation_end();
            }
            false
        }
        ActivationTriggerType::KeyboardShortcut => {
            let modifiers_mask = modifiers_mask_after(Some((vk, is_key_down)), key_is_held);
            match decide_shortcut_event(
                runtime_config.shortcut,
                modifiers_mask,
                vk,
                is_key_down,
                !is_key_down,
                activation_active,
            ) {
                ShortcutEventDecision::StartActivation => {
                    emit_activation_start_from_cursor();
                    true
                }
                ShortcutEventDecision::EndActivation => {
                    append_runtime_trace("hook.shortcut.end");
                    emit_activation_end();
                    false
                }
                ShortcutEventDecision::BlockEvent => true,
                ShortcutEventDecision::PassThrough => false,
            }
        }
    }
}

fn is_left_right_combo_start(msg_id: u32) -> bool {
    matches!(msg_id, WM_LBUTTONDOWN | WM_RBUTTONDOWN)
}

fn is_left_right_combo_end(msg_id: u32) -> bool {
    matches!(msg_id, WM_LBUTTONUP | WM_RBUTTONUP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_dismisses_only_while_overlay_visible() {
        assert!(is_dismiss_key(true, 0x1B, true));
        assert!(!is_dismiss_key(false, 0x1B, true));
        assert!(!is_dismiss_key(true, 0x1B, false));
        assert!(!is_dismiss_key(true, 0x20, true));
    }

    #[test]
    fn alt_tap_closes_a_toggled_wheel_on_release() {
        assert_eq!(alt_tap_step(false, true, true, true, false), (true, false));
        assert_eq!(alt_tap_step(true, true, true, false, false), (false, true));
    }

    #[test]
    fn alt_held_from_opening_the_wheel_does_not_close_it() {
        // Auto-repeat, then release.
        assert_eq!(alt_tap_step(false, true, true, true, true), (false, false));
        assert_eq!(alt_tap_step(false, true, true, false, true), (false, false));
    }

    #[test]
    fn alt_tap_is_dropped_by_another_key_or_a_closed_wheel() {
        assert_eq!(alt_tap_step(true, true, false, true, false), (false, false));
        assert_eq!(alt_tap_step(true, false, true, false, false), (false, false));
        assert_eq!(alt_tap_step(false, false, true, true, false), (false, false));
        // Releasing some other key leaves the tap alone.
        assert_eq!(alt_tap_step(true, true, false, false, true), (true, false));
    }

    #[test]
    fn button_events_are_forwarded_only_while_overlay_visible() {
        let left = MouseButton::Left;
        assert_eq!(button_event_to_forward(true, left, true), Some(MouseEventKind::ButtonDown(left)));
        assert_eq!(button_event_to_forward(true, left, false), Some(MouseEventKind::ButtonUp(left)));
        assert_eq!(button_event_to_forward(false, left, true), None);
        assert_eq!(button_event_to_forward(false, left, false), None);
    }

    #[test]
    fn parses_shortcut_config() {
        let shortcut = parse_shortcut_config("ctrl+space").expect("shortcut should parse");
        assert_eq!(shortcut.modifiers, MOD_CTRL);
        assert_eq!(shortcut.key_vk, 0x20);
    }

    #[test]
    fn matches_modifier_mouse_combo() {
        let combo = ActivationModifierMouse {
            modifier: ActivationModifierKey::Alt,
            mouse_button: ActivationMouseButton::RightClick,
        };
        assert!(matches_modifier_button(combo, MOD_ALT, MouseButton::Right));
        assert!(!matches_modifier_button(
            combo,
            MOD_CTRL,
            MouseButton::Right
        ));
    }

    #[test]
    fn shortcut_event_starts_on_exact_match() {
        let shortcut = ShortcutConfig {
            modifiers: MOD_CTRL,
            key_vk: 0x20,
        };

        assert_eq!(
            decide_shortcut_event(shortcut, MOD_CTRL, 0x20, true, false, false),
            ShortcutEventDecision::StartActivation
        );
    }

    #[test]
    fn shortcut_event_ends_when_main_key_released() {
        let shortcut = ShortcutConfig {
            modifiers: MOD_CTRL,
            key_vk: 0x20,
        };

        assert_eq!(
            decide_shortcut_event(shortcut, MOD_CTRL, 0x20, false, true, true),
            ShortcutEventDecision::EndActivation
        );
    }

    #[test]
    fn shortcut_event_ends_when_modifier_released() {
        let shortcut = ShortcutConfig {
            modifiers: MOD_CTRL,
            key_vk: 0x20,
        };

        assert_eq!(
            decide_shortcut_event(shortcut, 0, 0x41, false, true, true),
            ShortcutEventDecision::EndActivation
        );
    }

    #[test]
    fn shortcut_event_blocks_repeated_shortcut_while_active() {
        let shortcut = ShortcutConfig {
            modifiers: MOD_CTRL,
            key_vk: 0x20,
        };

        assert_eq!(
            decide_shortcut_event(shortcut, MOD_CTRL, 0x20, true, false, true),
            ShortcutEventDecision::BlockEvent
        );
    }

    #[test]
    fn shortcut_event_passes_unrelated_keys_when_inactive() {
        let shortcut = ShortcutConfig {
            modifiers: MOD_CTRL,
            key_vk: 0x20,
        };

        assert_eq!(
            decide_shortcut_event(shortcut, MOD_CTRL, 0x41, true, false, false),
            ShortcutEventDecision::PassThrough
        );
    }

    const LCTRL: u32 = VK_LCONTROL.0 as u32;
    const RCTRL: u32 = VK_RCONTROL.0 as u32;

    #[test]
    fn modifier_after_button_starts_activation() {
        assert!(modifier_press_completes_pair(true, true, false, true, false, false));
    }

    #[test]
    fn modifier_after_button_needs_a_fresh_press_of_the_right_key() {
        // Wrong key, key release, auto-repeat, button not held.
        assert!(!modifier_press_completes_pair(false, true, false, true, false, false));
        assert!(!modifier_press_completes_pair(true, false, false, true, false, false));
        assert!(!modifier_press_completes_pair(true, true, true, true, false, false));
        assert!(!modifier_press_completes_pair(true, true, false, false, false, false));
        // Already activated, or the wheel is open.
        assert!(!modifier_press_completes_pair(true, true, false, true, true, false));
        assert!(!modifier_press_completes_pair(true, true, false, true, false, true));
    }

    #[test]
    fn modifiers_mask_counts_the_key_being_pressed() {
        assert_eq!(modifiers_mask_after(Some((LCTRL, true)), |_| false), MOD_CTRL);
    }

    #[test]
    fn modifiers_mask_drops_the_key_being_released() {
        assert_eq!(modifiers_mask_after(Some((LCTRL, false)), |vk| vk == LCTRL), 0);
        // The other Ctrl is still held.
        assert_eq!(
            modifiers_mask_after(Some((LCTRL, false)), |vk| vk == LCTRL || vk == RCTRL),
            MOD_CTRL
        );
    }

    #[test]
    fn releasing_the_modifier_first_ends_the_shortcut() {
        let shortcut = ShortcutConfig { modifiers: MOD_CTRL, key_vk: 0x20 };
        let mask = modifiers_mask_after(Some((LCTRL, false)), |vk| vk == LCTRL);
        assert_eq!(
            decide_shortcut_event(shortcut, mask, LCTRL, false, true, true),
            ShortcutEventDecision::EndActivation
        );
    }

    #[test]
    fn key_releases_are_never_blocked_by_an_active_shortcut() {
        let shortcut = ShortcutConfig { modifiers: MOD_CTRL, key_vk: 0x20 };
        assert_eq!(
            decide_shortcut_event(shortcut, MOD_CTRL, 0x41, false, true, true),
            ShortcutEventDecision::PassThrough
        );
    }

    #[test]
    fn hook_is_inactive_when_thread_id_is_zero() {
        HOOK_TID.store(0, Ordering::Relaxed);
        assert!(!is_hook_active());
    }

    #[test]
    fn hook_enabled_toggles_and_resets_capture_when_paused() {
        set_hook_enabled(true);
        assert!(is_hook_enabled());

        // Simulate in-progress capture, then pause: capture must be cleared.
        ACTIVATION_ACTIVE.store(true, Ordering::Relaxed);
        OVERLAY_ACTIVE.store(true, Ordering::Relaxed);
        let next = toggle_hook_enabled();
        assert!(!next);
        assert!(!is_hook_enabled());
        assert!(!ACTIVATION_ACTIVE.load(Ordering::Relaxed));
        assert!(!OVERLAY_ACTIVE.load(Ordering::Relaxed));

        // Restore enabled state for other tests.
        set_hook_enabled(true);
        assert!(is_hook_enabled());
    }

    #[test]
    fn test_mouse_combo_release_passes_through() {
        // When trigger button release occurs during activation:
        // Must return EndActivation (which passes through to OS) and never BlockEvent
        let decision = decide_mouse_button_event(false, true, true, false);
        assert_eq!(decision, MouseEventDecision::EndActivation);

        // When non-trigger button release occurs while overlay is visible:
        // Must return PassThrough and never BlockEvent
        let decision = decide_mouse_button_event(false, false, false, true);
        assert_eq!(decision, MouseEventDecision::PassThrough);
        // Confirm button down starts activation and blocks OS
        let decision = decide_mouse_button_event(true, true, false, false);
        assert_eq!(decision, MouseEventDecision::StartActivation);

        // Confirm button down during overlay blocks OS
        let decision = decide_mouse_button_event(true, false, false, true);
        assert_eq!(decision, MouseEventDecision::BlockEvent);
    }

    #[test]
    fn modifier_mouse_button_release_ends_after_modifier_was_released() {
        assert_eq!(
            decide_modifier_mouse_event(false, false, true, true, true),
            MouseEventDecision::EndActivation
        );
    }

    #[test]
    fn modifier_mouse_wrong_button_release_does_not_end_activation() {
        assert_eq!(
            decide_modifier_mouse_event(false, false, false, true, true),
            MouseEventDecision::PassThrough
        );
    }

    #[test]
    fn modifier_mouse_start_still_requires_modifier_and_button() {
        assert_eq!(
            decide_modifier_mouse_event(true, false, true, false, false),
            MouseEventDecision::PassThrough
        );
        assert_eq!(
            decide_modifier_mouse_event(true, true, true, false, false),
            MouseEventDecision::StartActivation
        );
    }

    #[test]
    fn configured_modifier_key_matches_generic_and_side_specific_virtual_keys() {
        assert!(is_configured_modifier_key(
            ActivationModifierKey::Ctrl,
            VK_CONTROL.0 as u32
        ));
        assert!(is_configured_modifier_key(
            ActivationModifierKey::Ctrl,
            VK_LCONTROL.0 as u32
        ));
        assert!(is_configured_modifier_key(
            ActivationModifierKey::Ctrl,
            VK_RCONTROL.0 as u32
        ));
        assert!(is_configured_modifier_key(
            ActivationModifierKey::Alt,
            VK_MENU.0 as u32
        ));
        assert!(is_configured_modifier_key(
            ActivationModifierKey::Alt,
            VK_LMENU.0 as u32
        ));
        assert!(is_configured_modifier_key(
            ActivationModifierKey::Alt,
            VK_RMENU.0 as u32
        ));
        assert!(is_configured_modifier_key(
            ActivationModifierKey::Shift,
            VK_SHIFT.0 as u32
        ));
        assert!(is_configured_modifier_key(
            ActivationModifierKey::Shift,
            VK_LSHIFT.0 as u32
        ));
        assert!(is_configured_modifier_key(
            ActivationModifierKey::Shift,
            VK_RSHIFT.0 as u32
        ));
        assert!(!is_configured_modifier_key(
            ActivationModifierKey::Alt,
            0x41
        ));
    }

    #[test]
    fn moves_past_the_screen_edge_stay_on_the_monitor() {
        let monitor = (-1920, 0, 0, 1080);
        assert_eq!(clamp_to_monitor((-900, 500), monitor), (-900, 500));
        assert_eq!(clamp_to_monitor((-2000, -40), monitor), (-1920, 0));
        assert_eq!(clamp_to_monitor((30, 1200), monitor), (-1, 1079));
    }
}
