use crate::app::append_runtime_trace;
use crate::config::{ActionConfig, AppConfig, Direction, SystemCommand};
use crate::input::Point;
use crate::overlay_memory;
use serde::Serialize;
use tauri::{PhysicalPosition, WebviewWindow};
use tracing::{error, info};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

pub const OVERLAY_SIZE: i32 = 440;
pub const OVERLAY_HALF_SIZE: i32 = OVERLAY_SIZE / 2;

#[derive(Clone, Serialize)]
pub struct OverlayItem {
    pub direction: String,
    pub label: String,
    pub action_type: String,
    pub icon: String,
    /// Short "what will run" text for the center-hub preview.
    pub detail: String,
    /// Cached og:image file for open_url actions (see link_preview).
    pub image: Option<String>,
    /// Cached real icon file: the site's (SVG preferred) or the program's.
    pub favicon: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct OverlayPayload {
    pub items: u8,
    pub selected: Option<Direction>,
    pub action_items: Vec<OverlayItem>,
    pub deadzone_px: f64,
    pub radius_px: f64,
    pub show_labels: bool,
    pub animation_speed: String,
    pub hover_effects: bool,
    /// Toggle mode: the hub says "Click to close" instead of "Release to cancel".
    pub toggle_mode: bool,
    /// Name of the group this wheel belongs to; its centre leads back.
    pub group_label: Option<String>,
}

fn overlay_payload(
    config: &AppConfig,
    selected: Option<Direction>,
    group_label: Option<&str>,
) -> OverlayPayload {
    OverlayPayload {
        items: config.overlay.items,
        selected,
        action_items: build_action_items(config),
        deadzone_px: config.trigger.deadzone_px,
        radius_px: config.overlay.radius_px,
        show_labels: config.overlay.show_labels,
        animation_speed: config.overlay.animation_speed.clone(),
        hover_effects: config.overlay.hover_effects,
        toggle_mode: config.trigger.trigger_type == crate::config::TriggerType::Toggle,
        group_label: group_label.map(str::to_string),
    }
}

fn direction_to_icon(action: &ActionConfig) -> String {
    match action {
        ActionConfig::OpenUrl { .. } => "language".to_string(),
        ActionConfig::OpenApp { .. } => "apps".to_string(),
        ActionConfig::OpenFolder { .. } => "folder_open".to_string(),
        ActionConfig::Hotkey { .. } => "keyboard".to_string(),
        ActionConfig::PasteText { .. } => "content_paste".to_string(),
        ActionConfig::System { value, .. } => system_glyph(*value).to_string(),
        ActionConfig::Sequence { .. } => "sequence".to_string(),
        ActionConfig::Group { .. } => "group".to_string(),
    }
}

/// Glyph names in src/actionGlyphs.ts, equal to the config values.
fn system_glyph(command: SystemCommand) -> &'static str {
    match command {
        SystemCommand::VolumeUp => "volume_up",
        SystemCommand::VolumeDown => "volume_down",
        SystemCommand::VolumeMute => "volume_mute",
        SystemCommand::MediaPlayPause => "media_play_pause",
        SystemCommand::MediaNext => "media_next",
        SystemCommand::MediaPrevious => "media_previous",
        SystemCommand::Screenshot => "screenshot",
        SystemCommand::LockScreen => "lock_screen",
    }
}

fn counted(count: usize, noun: &str) -> String {
    format!("{} {}{}", count, noun, if count == 1 { "" } else { "s" })
}

/// Preview text for an action. paste_text stays empty on purpose so its
/// content never appears on screen (e.g. while screen sharing).
fn action_detail(action: &ActionConfig) -> String {
    match action {
        ActionConfig::OpenUrl { value, .. } => url_host(value),
        ActionConfig::OpenApp { value, .. } => last_path_segment(value).to_string(),
        ActionConfig::OpenFolder { value, .. } => format!("…\\{}", last_path_segment(value)),
        ActionConfig::Hotkey { value, .. } => value.clone(),
        ActionConfig::System { value, .. } if value.is_volume_step() => "Scroll to adjust".to_string(),
        ActionConfig::PasteText { .. } | ActionConfig::System { .. } => String::new(),
        ActionConfig::Sequence { steps, .. } => counted(steps.len(), "step"),
        ActionConfig::Group { actions, .. } => counted(actions.len(), "action"),
    }
}

fn url_host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest).to_ascii_lowercase();
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

fn last_path_segment(path: &str) -> &str {
    path.split(['\\', '/'])
        .rfind(|segment| !segment.is_empty())
        .unwrap_or(path)
}

fn direction_to_key(dir: Direction) -> String {
    match dir {
        Direction::Up => "up".to_string(),
        Direction::UpRight => "up_right".to_string(),
        Direction::Right => "right".to_string(),
        Direction::DownRight => "down_right".to_string(),
        Direction::Down => "down".to_string(),
        Direction::DownLeft => "down_left".to_string(),
        Direction::Left => "left".to_string(),
        Direction::UpLeft => "up_left".to_string(),
    }
}

fn build_action_items(config: &AppConfig) -> Vec<OverlayItem> {
    build_action_items_with(config, crate::link_preview::previews_dir().as_deref())
}

fn site_assets(action: &ActionConfig, previews: Option<&std::path::Path>) -> (Option<String>, Option<String>) {
    let Some(dir) = previews else {
        return (None, None);
    };
    let as_string = |p: std::path::PathBuf| p.to_string_lossy().into_owned();
    match action {
        ActionConfig::OpenUrl { value, .. } => {
            let Some(site) = crate::link_preview::normalize_site_url(value) else {
                return (None, None);
            };
            let assets = crate::link_preview::cached_assets(dir, &site);
            (assets.image.map(as_string), assets.icon.map(as_string))
        }
        ActionConfig::OpenApp { value, .. } => (None, crate::app_icons::cached_icon(dir, value).map(as_string)),
        _ => (None, None),
    }
}

/// The slots of a wheel, clockwise from the top.
pub fn slot_directions(items: u8) -> Vec<Direction> {
    if items == 4 {
        vec![
            Direction::Up,
            Direction::Right,
            Direction::Down,
            Direction::Left,
        ]
    } else {
        vec![
            Direction::Up,
            Direction::UpRight,
            Direction::Right,
            Direction::DownRight,
            Direction::Down,
            Direction::DownLeft,
            Direction::Left,
            Direction::UpLeft,
        ]
    }
}

fn build_action_items_with(config: &AppConfig, previews: Option<&std::path::Path>) -> Vec<OverlayItem> {
    slot_directions(config.overlay.items)
        .into_iter()
        .filter_map(|dir| {
            config.actions.get(&dir).map(|action| {
                let action_type = match action {
                    ActionConfig::OpenUrl { .. } => "open_url",
                    ActionConfig::OpenApp { .. } => "open_app",
                    ActionConfig::OpenFolder { .. } => "open_folder",
                    ActionConfig::Hotkey { .. } => "hotkey",
                    ActionConfig::PasteText { .. } => "paste_text",
                    ActionConfig::System { .. } => "system",
                    ActionConfig::Sequence { .. } => "sequence",
                    ActionConfig::Group { .. } => "group",
                }
                .to_string();
                let (image, favicon) = site_assets(action, previews);
                OverlayItem {
                    direction: direction_to_key(dir),
                    label: action.label().to_string(),
                    action_type,
                    icon: direction_to_icon(action),
                    detail: action_detail(action),
                    image,
                    favicon,
                }
            })
        })
        .collect()
}

fn trace_overlay_payload(event_name: &str, payload: &OverlayPayload) {
    let items = payload
        .action_items
        .iter()
        .map(|item| format!("{}={}", item.direction, item.label))
        .collect::<Vec<_>>()
        .join(",");
    append_runtime_trace(&format!(
        "{} items={} selected={:?} actions=[{}]",
        event_name, payload.items, payload.selected, items
    ));
}

fn apply_overlay_payload<R: tauri::Runtime>(
    window: &WebviewWindow<R>,
    event_name: &str,
    mode: &str,
    payload: OverlayPayload,
) {
    trace_overlay_payload(event_name, &payload);

    let payload_json = match serde_json::to_string(&payload) {
        Ok(json) => json,
        Err(e) => {
            append_runtime_trace(&format!("{}.serialize.err {}", event_name, e));
            return;
        }
    };
    let mode_json = serde_json::to_string(mode).unwrap_or_else(|_| "\"update\"".to_string());
    let script = format!(
        "window.__orbitApplyOverlayPayload && window.__orbitApplyOverlayPayload({}, {});",
        payload_json, mode_json
    );
    if let Err(e) = window.eval(script) {
        append_runtime_trace(&format!("{}.eval.err {}", event_name, e));
    }
}

pub fn setup_overlay(window: &WebviewWindow) {
    append_runtime_trace("overlay.setup.begin");
    if let Err(e) = window.set_focusable(false) {
        error!("Failed to make overlay unfocusable: {}", e);
        append_runtime_trace(&format!("overlay.setup.focusable.err {}", e));
    }
    if let Err(e) = window.set_ignore_cursor_events(true) {
        error!("Failed to make overlay click-through: {}", e);
        append_runtime_trace(&format!("overlay.setup.ignore_cursor.err {}", e));
    }

    if let Ok(hwnd) = window.hwnd() {
        let hwnd = HWND(hwnd.0 as _);
        unsafe {
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            // WS_EX_LAYERED enables per-pixel alpha (WebView2 handles it)
            // WS_EX_TOOLWINDOW hides from taskbar/alt-tab
            // WS_EX_TOPMOST keeps on top (backup; tauri alwaysOnTop also sets this)
            let new_ex_style = ex_style
                | WS_EX_LAYERED.0 as i32
                | WS_EX_TOOLWINDOW.0 as i32
                | WS_EX_TOPMOST.0 as i32;
            SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex_style);
            // Do NOT call SetLayeredWindowAttributes — let WebView2 manage per-pixel alpha
            // Calling it with LWA_ALPHA would disable the compositor transparency
            info!("Overlay window Win32 styles applied (per-pixel alpha mode)");
            append_runtime_trace("overlay.setup.styles.ok");
        }
    } else {
        error!("Failed to get overlay window HWND");
        append_runtime_trace("overlay.setup.hwnd.err");
    }
}

/// From the wheel's centre to its rim: the slot radius plus half a slot and the
/// ring's margin (see --ring-size in main.ts).
fn wheel_radius_px(config: &AppConfig) -> f64 {
    config.overlay.radius_px + 46.0
}

/// Where the wheel for `origin` goes, and the scale of that monitor.
pub fn place_on_monitor(window: &WebviewWindow, origin: Point, config: &AppConfig) -> (Point, f64) {
    let monitor = window.monitor_from_point(origin.x as f64, origin.y as f64).ok().flatten();
    let Some(monitor) = monitor else {
        return (origin, window.scale_factor().unwrap_or(1.0));
    };
    let scale = monitor.scale_factor();
    let (position, size) = (monitor.position(), monitor.size());
    let bounds = (
        Point { x: position.x, y: position.y },
        Point { x: position.x + size.width as i32, y: position.y + size.height as i32 },
    );
    let radius = (wheel_radius_px(config) * scale).ceil() as i32;
    (wheel_center_on_monitor(origin, bounds, radius), scale)
}

pub fn calculate_overlay_window_position(origin: Point, scale_factor: f64) -> (i32, i32) {
    let physical_half_size = (OVERLAY_HALF_SIZE as f64 * scale_factor).round() as i32;
    (origin.x - physical_half_size, origin.y - physical_half_size)
}

/// Nearest centre to `origin` that keeps the whole wheel on the monitor.
pub fn wheel_center_on_monitor(origin: Point, (min, max): (Point, Point), wheel_radius: i32) -> Point {
    let fit = |at: i32, low: i32, high: i32| {
        if high - low < 2 * wheel_radius {
            (low + high) / 2
        } else {
            at.clamp(low + wheel_radius, high - wheel_radius)
        }
    };
    Point { x: fit(origin.x, min.x, max.x), y: fit(origin.y, min.y, max.y) }
}

/// A wheel about to be drawn: the main one, or a group's when it has a label.
pub struct WheelView<'a> {
    pub center: Point,
    pub scale: f64,
    pub config: &'a AppConfig,
    pub selected: Option<Direction>,
    pub group_label: Option<&'a str>,
}

pub fn show_overlay(window: &WebviewWindow, view: WheelView) {
    let WheelView { center, scale, config, selected, group_label } = view;
    append_runtime_trace(&format!("overlay.show.begin {},{}", center.x, center.y));
    let (x, y) = calculate_overlay_window_position(center, scale);
    if let Err(e) = window.set_position(PhysicalPosition::new(x, y)) {
        error!("Failed to set overlay position: {}", e);
        append_runtime_trace(&format!("overlay.show.position.err {}", e));
    }

    let payload = overlay_payload(config, selected, group_label);
    overlay_memory::wake(window);
    if let Err(e) = window.show() {
        error!("Failed to show overlay: {}", e);
        append_runtime_trace(&format!("overlay.show.err {}", e));
    } else {
        append_runtime_trace("overlay.show.ok");
    }
    apply_overlay_payload(window, "overlay.show.payload", "show", payload);

    if let Err(e) = window.set_ignore_cursor_events(false) {
        error!("Failed to enable overlay hover events: {}", e);
        append_runtime_trace(&format!("overlay.show.ignore_cursor.err {}", e));
    }
}

/// Highlight the slot the trigger loop has selected. The page never decides this
/// itself, so what is lit is always what a click or a release runs.
pub fn update_overlay_selection(window: &WebviewWindow, selected: Option<Direction>) {
    let key = selected.map(direction_to_key);
    eval_page_call(window, "__orbitSelect", &serde_json::json!(key));
}

/// Acknowledge an action that left the wheel open.
pub fn pulse_overlay_slot(window: &WebviewWindow, direction: Direction) {
    eval_page_call(window, "__orbitPulse", &serde_json::json!(direction_to_key(direction)));
}

fn eval_page_call(window: &WebviewWindow, function: &str, argument: &serde_json::Value) {
    let script = format!("window.{function} && window.{function}({argument});");
    if let Err(e) = window.eval(script) {
        append_runtime_trace(&format!("overlay.{function}.eval.err {e}"));
    }
}

pub fn reload_overlay_config<R: tauri::Runtime>(window: &WebviewWindow<R>, config: &AppConfig) {
    // A hidden wheel may be suspended, and every show sends the full payload.
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    let payload = overlay_payload(config, None, None);
    apply_overlay_payload(window, "overlay.reload.payload", "reload", payload);
}

pub fn hide_overlay(window: &WebviewWindow) {
    append_runtime_trace("overlay.hide.begin");
    if let Err(e) = window.set_ignore_cursor_events(true) {
        append_runtime_trace(&format!("overlay.hide.ignore_cursor.err {}", e));
    }
    // Let the page reset its state, so the next show starts clean and animates.
    if let Err(e) = window.eval("window.__orbitOverlayHidden && window.__orbitOverlayHidden();") {
        append_runtime_trace(&format!("overlay.hide.eval.err {}", e));
    }
    let first_hide_failed = if let Err(e) = window.hide() {
        error!("Failed to hide overlay: {}", e);
        append_runtime_trace(&format!("overlay.hide.err {}", e));
        true
    } else {
        append_runtime_trace("overlay.hide.ok");
        false
    };
    if let Err(e) = window.set_position(PhysicalPosition::new(-10_000, -10_000)) {
        append_runtime_trace(&format!("overlay.hide.reposition.err {}", e));
    } else {
        append_runtime_trace("overlay.hide.reposition.ok");
    }
    if first_hide_failed {
        if let Err(e) = window.hide() {
            error!("Failed to hide overlay after reposition retry: {}", e);
            append_runtime_trace(&format!("overlay.hide.retry.err {}", e));
        } else {
            append_runtime_trace("overlay.hide.retry.ok");
        }
    }
    overlay_memory::sleep_after(window, overlay_memory::SLEEP_DELAY);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults::default_config;

    #[test]
    fn payload_reports_toggle_mode() {
        let mut config = default_config();
        assert!(!overlay_payload(&config, None, None).toggle_mode);
        config.trigger.trigger_type = crate::config::TriggerType::Toggle;
        assert!(overlay_payload(&config, None, None).toggle_mode);
    }

    fn url(v: &str) -> ActionConfig {
        ActionConfig::OpenUrl { label: "x".into(), value: v.into() }
    }

    #[test]
    fn action_detail_url_shows_bare_host() {
        assert_eq!(action_detail(&url("https://www.youtube.com/")), "youtube.com");
        assert_eq!(action_detail(&url("https://www.facebook.com/?locale=th_TH")), "facebook.com");
        assert_eq!(action_detail(&url("localhost:3000/x")), "localhost:3000");
        assert_eq!(action_detail(&url("http://GitHub.com/dashboard")), "github.com");
        assert_eq!(action_detail(&url("https://example.com#top")), "example.com");
    }

    #[test]
    fn action_detail_app_shows_file_name() {
        let app = |v: &str| ActionConfig::OpenApp { label: "x".into(), value: v.into() };
        assert_eq!(action_detail(&app("C:\\Program Files\\Code\\Code.exe")), "Code.exe");
        assert_eq!(action_detail(&app("C:/tools/app.exe")), "app.exe");
    }

    #[test]
    fn action_detail_folder_shows_last_segment() {
        let dir = |v: &str| ActionConfig::OpenFolder { label: "x".into(), value: v.into() };
        assert_eq!(action_detail(&dir("D:\\Work\\Downloads\\")), "…\\Downloads");
        assert_eq!(action_detail(&dir("D:/Work/Music")), "…\\Music");
    }

    #[test]
    fn action_detail_hotkey_is_raw_and_paste_is_hidden() {
        let hk = ActionConfig::Hotkey { label: "x".into(), value: "ctrl+shift+t".into() };
        assert_eq!(action_detail(&hk), "ctrl+shift+t");
        let paste = ActionConfig::PasteText { label: "x".into(), value: "my secret address".into() };
        assert_eq!(action_detail(&paste), "");
    }

    #[test]
    fn url_items_carry_cached_site_assets() {
        let dir = std::env::temp_dir().join(format!("orbit-overlay-assets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stem = crate::link_preview::cache_stem("https://www.youtube.com/");
        let icon = dir.join(format!("{stem}-icon.svg"));
        let image = dir.join(format!("{stem}-image.jpg"));
        std::fs::write(&icon, "<svg/>").unwrap();
        std::fs::write(&image, "jpg").unwrap();

        let mut config = default_config();
        config.actions.clear();
        config.actions.insert(Direction::Right, url("https://www.youtube.com/"));
        config.actions.insert(
            Direction::Left,
            ActionConfig::Hotkey { label: "k".into(), value: "ctrl+k".into() },
        );
        let items = build_action_items_with(&config, Some(&dir));
        let yt = items.iter().find(|i| i.direction == "right").unwrap();
        assert_eq!(yt.favicon.as_deref(), Some(icon.to_string_lossy().as_ref()));
        assert_eq!(yt.image.as_deref(), Some(image.to_string_lossy().as_ref()));
        let hk = items.iter().find(|i| i.direction == "left").unwrap();
        assert_eq!(hk.favicon, None);
        assert_eq!(hk.image, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_items_carry_their_cached_icon() {
        let dir = std::env::temp_dir().join(format!("orbit-overlay-app-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let icon = dir.join(format!("{}-icon.png", crate::link_preview::cache_stem("app:wt.exe")));
        std::fs::write(&icon, "png").unwrap();
        let app = |v: &str| ActionConfig::OpenApp { label: "x".into(), value: v.into() };
        let icon = icon.to_string_lossy().into_owned();
        assert_eq!(site_assets(&app("WT.exe"), Some(&dir)), (None, Some(icon)));
        assert_eq!(site_assets(&app("other.exe"), Some(&dir)), (None, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn overlay_items_carry_detail() {
        let config = default_config();
        let items = build_action_items(&config);
        assert!(!items.is_empty());
        for item in &items {
            let dir = config
                .actions
                .iter()
                .find(|(d, _)| direction_to_key(**d) == item.direction)
                .map(|(_, a)| a)
                .expect("item comes from a configured action");
            assert_eq!(item.detail, action_detail(dir));
        }
    }

    #[test]
    fn test_direction_to_key() {
        assert_eq!(direction_to_key(Direction::Up), "up");
        assert_eq!(direction_to_key(Direction::DownLeft), "down_left");
    }

    #[test]
    fn test_direction_to_icon() {
        let action = ActionConfig::OpenUrl {
            label: "Test".to_string(),
            value: "http".to_string(),
        };
        assert_eq!(direction_to_icon(&action), "language");

        let action = ActionConfig::Hotkey {
            label: "Test".to_string(),
            value: "ctrl+c".to_string(),
        };
        assert_eq!(direction_to_icon(&action), "keyboard");
    }

    #[test]
    fn test_build_action_items() {
        let config = default_config();
        let items = build_action_items(&config);
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].direction, "up");
        assert_eq!(items[1].direction, "right");
        assert_eq!(items[2].direction, "down");
        assert_eq!(items[3].direction, "left");
    }

    #[test]
    fn build_action_items_includes_diagonal_actions_for_eight_item_overlay() {
        let mut config = default_config();
        config.overlay.items = 8;
        config.actions.insert(
            Direction::UpLeft,
            ActionConfig::OpenUrl {
                label: "Docs".to_string(),
                value: "https://example.com".to_string(),
            },
        );

        let items = build_action_items(&config);

        assert_eq!(items.len(), 5);
        assert!(items.iter().any(|item| item.direction == "up_left"));
    }

    #[test]
    fn build_action_items_maps_all_supported_action_types() {
        let mut config = default_config();
        config.overlay.items = 8;
        config.actions.clear();
        config.actions.insert(
            Direction::Up,
            ActionConfig::OpenUrl { label: "u".into(), value: "https://x".into() },
        );
        config.actions.insert(
            Direction::Right,
            ActionConfig::OpenApp { label: "a".into(), value: "wt.exe".into() },
        );
        config.actions.insert(
            Direction::Down,
            ActionConfig::OpenFolder { label: "f".into(), value: "C:/".into() },
        );
        config.actions.insert(
            Direction::Left,
            ActionConfig::Hotkey { label: "h".into(), value: "ctrl+c".into() },
        );
        config.actions.insert(
            Direction::UpLeft,
            ActionConfig::PasteText { label: "p".into(), value: "hello".into() },
        );

        let items = build_action_items(&config);
        let mut types: Vec<&str> = items.iter().map(|i| i.action_type.as_str()).collect();
        types.sort_unstable();
        assert_eq!(
            types,
            vec!["hotkey", "open_app", "open_folder", "open_url", "paste_text"]
        );
    }

    #[test]
    fn window_position_centers_on_origin_for_various_scale_factors() {
        let origin = Point { x: 1000, y: 800 };

        // 100% scale factor (half size = 220)
        let (x100, y100) = calculate_overlay_window_position(origin, 1.0);
        assert_eq!(x100, 780);
        assert_eq!(y100, 580);

        // 125% scale factor (half size = round(220 * 1.25) = 275)
        let (x125, y125) = calculate_overlay_window_position(origin, 1.25);
        assert_eq!(x125, 725);
        assert_eq!(y125, 525);

        // 150% scale factor (half size = round(220 * 1.5) = 330)
        let (x150, y150) = calculate_overlay_window_position(origin, 1.5);
        assert_eq!(x150, 670);
        assert_eq!(y150, 470);

        // 200% scale factor (half size = round(220 * 2.0) = 440)
        let (x200, y200) = calculate_overlay_window_position(origin, 2.0);
        assert_eq!(x200, 560);
        assert_eq!(y200, 360);
    }

    #[test]
    fn wheel_is_kept_inside_the_monitor() {
        // A second monitor left of the main one.
        let monitor = (Point { x: -1920, y: 0 }, Point { x: 0, y: 1080 });
        let at = |x, y| wheel_center_on_monitor(Point { x, y }, monitor, 142);
        assert_eq!(at(-900, 500), Point { x: -900, y: 500 });
        assert_eq!(at(-1920, 0), Point { x: -1778, y: 142 });
        assert_eq!(at(-1, 1079), Point { x: -142, y: 938 });
    }

    #[test]
    fn wheel_larger_than_the_monitor_is_centred() {
        let monitor = (Point { x: 0, y: 0 }, Point { x: 200, y: 1000 });
        assert_eq!(
            wheel_center_on_monitor(Point { x: 10, y: 500 }, monitor, 142),
            Point { x: 100, y: 500 }
        );
    }
}
