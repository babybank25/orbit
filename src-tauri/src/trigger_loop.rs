use std::sync::mpsc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tracing::{error, info};

use crate::app::append_runtime_trace;
use crate::config::{ActionConfig, AppConfig, Direction, SystemCommand};
use crate::foreground::{get_foreground_executable_name, is_disabled_app};
use crate::hook::{
    clear_trigger_capture, reset_mouse_states, set_overlay_active, start_mouse_hook, HookEvent,
};
use crate::input::{MouseEvent, MouseEventKind, Point, TriggerCommand, TriggerStateMachine};
use crate::overlay::{self, WheelView};

fn current_config(app_handle: &AppHandle) -> Option<AppConfig> {
    let state = app_handle.state::<std::sync::Mutex<AppConfig>>();
    let result = match state.lock() {
        Ok(config) => Some(config.clone()),
        Err(_) => {
            error!("Failed to lock app config state");
            None
        }
    };
    result
}

type Actions = std::collections::HashMap<Direction, ActionConfig>;

fn directions_of(actions: &Actions) -> Vec<Direction> {
    actions.keys().copied().collect()
}

fn directions_where(actions: &Actions, matches: impl Fn(&ActionConfig) -> bool) -> Vec<Direction> {
    actions
        .iter()
        .filter(|(_, action)| matches(action))
        .map(|(direction, _)| *direction)
        .collect()
}

/// A group with nothing to show in this many slots has no wheel to open.
fn opens_group(action: &ActionConfig, items: u8) -> bool {
    let shown = overlay::slot_directions(items);
    matches!(action, ActionConfig::Group { actions, .. } if shown.iter().any(|d| actions.contains_key(d)))
}

fn is_repeatable(action: &ActionConfig) -> bool {
    matches!(action, ActionConfig::System { value, .. } if value.is_repeatable())
}

fn is_volume_step(action: &ActionConfig) -> bool {
    matches!(action, ActionConfig::System { value, .. } if value.is_volume_step())
}

/// The group whose wheel is open.
struct OpenedGroup {
    label: String,
    parent_actions: Actions,
}

/// Draw the wheel the state machine has just opened. In toggle mode it is moved
/// away from screen edges and the state machine follows, because clicks have to
/// land on slots. Hold mode only reads the direction from where the press began,
/// so there the drawing alone moves.
fn show_wheel(
    app_handle: &AppHandle,
    state_machine: &mut TriggerStateMachine,
    origin: Point,
    config: &AppConfig,
    group: Option<&OpenedGroup>,
) -> bool {
    let Some(window) = app_handle.get_webview_window("overlay") else {
        return false;
    };
    let (center, scale) = overlay::place_on_monitor(&window, origin, config);
    let is_toggle = config.trigger.trigger_type == crate::config::TriggerType::Toggle;
    state_machine.place_wheel(if is_toggle { center } else { origin }, scale);
    overlay::show_overlay(
        &window,
        WheelView {
            center,
            scale,
            config,
            selected: state_machine.selected(),
            group_label: group.map(|group| group.label.as_str()),
        },
    );
    true
}

/// Replace the wheel on screen with another set of actions.
fn switch_wheel(
    app_handle: &AppHandle,
    state_machine: &mut TriggerStateMachine,
    origin: Point,
    cached_config: &AppConfig,
    actions: &Actions,
    group: Option<&OpenedGroup>,
) {
    let mut config = latest_config_or_cached(app_handle, cached_config);
    config.actions = actions.clone();
    state_machine.update_config(
        config.trigger.hold_ms,
        config.trigger.deadzone_px,
        config.overlay.items,
        config.overlay.radius_px,
        directions_of(actions),
    );
    show_wheel(app_handle, state_machine, origin, &config, group);
}

fn latest_config_or_cached(app_handle: &AppHandle, cached: &AppConfig) -> AppConfig {
    current_config(app_handle).unwrap_or_else(|| cached.clone())
}

fn prefer_safety_command(
    event_command: TriggerCommand,
    safety_command: TriggerCommand,
) -> TriggerCommand {
    match safety_command {
        TriggerCommand::None => event_command,
        command => command,
    }
}

fn elapsed_ms(started_at: Instant) -> u64 {
    started_at.elapsed().as_millis() as u64
}

fn cleanup_visible_overlay(app_handle: &AppHandle, trace_reason: &str) {
    append_runtime_trace(trace_reason);
    set_overlay_active(false);
    clear_trigger_capture();
    reset_mouse_states();
    if let Some(window) = app_handle.get_webview_window("overlay") {
        overlay::hide_overlay(&window);
    } else {
        append_runtime_trace("trigger_loop.cleanup.window_missing");
    }
}

fn recover_after_overlay_show_abort(state_machine: &mut TriggerStateMachine, trace_reason: &str) {
    append_runtime_trace(trace_reason);
    clear_trigger_capture();
    reset_mouse_states();
    set_overlay_active(false);
    state_machine.reset_to_idle();
}

pub fn start(app_handle: AppHandle) {
    let (tx, rx) = mpsc::channel();
    start_mouse_hook(tx);
    append_runtime_trace("trigger_loop.start");

    let initial_config = match current_config(&app_handle) {
        Some(config) => config,
        None => return,
    };

    let mut state_machine = TriggerStateMachine::new(
        initial_config.trigger.hold_ms,
        initial_config.trigger.deadzone_px,
        initial_config.overlay.items,
    );

    std::thread::spawn(move || {
        info!("Trigger loop started");
        let tick_rate = Duration::from_millis(16);
        let clock_start = Instant::now();
        let mut last_tick = Instant::now();
        // The action set currently in effect for an activation. Resolved from the
        // foreground app at ShowOverlay (profile override or global fallback).
        let mut active_actions = current_config(&app_handle)
            .map(|c| c.actions)
            .unwrap_or_default();

        let mut opened_group: Option<OpenedGroup> = None;
        let mut pending_event = None;

        loop {
            let timeout = tick_rate.saturating_sub(last_tick.elapsed());
            let current_config = match current_config(&app_handle) {
                Some(config) => config,
                None => continue,
            };
            state_machine.update_config(
                current_config.trigger.hold_ms,
                current_config.trigger.deadzone_px,
                current_config.overlay.items,
                current_config.overlay.radius_px,
                directions_of(&active_actions),
            );
            state_machine.set_group_directions(directions_where(&active_actions, |action| {
                opens_group(action, current_config.overlay.items)
            }));
            state_machine.set_repeatable_directions(
                directions_where(&active_actions, is_repeatable),
                directions_where(&active_actions, is_volume_step),
            );
            state_machine.set_in_group(opened_group.is_some());
            state_machine.set_toggle_mode(
                current_config.trigger.trigger_type == crate::config::TriggerType::Toggle,
            );

            let event = match pending_event.take() {
                Some(ev) => Some(ev),
                None => match rx.recv_timeout(timeout) {
                    Ok(ev) => Some(ev),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        error!("Hook channel disconnected");
                        cleanup_visible_overlay(&app_handle, "trigger_loop.channel_disconnected");
                        break;
                    }
                },
            };

            let event_command = match event {
                Some(HookEvent::Mouse(event)) => {
                    let event = if event.kind == MouseEventKind::Move {
                        let (latest, pending) = drain_mouse_moves(event, &rx);
                        pending_event = pending;
                        latest
                    } else {
                        event
                    };
                    state_machine.handle_event(&event, elapsed_ms(clock_start))
                }
                Some(HookEvent::ActivationStart { origin }) => {
                    state_machine.start_activation(origin, elapsed_ms(clock_start))
                }
                Some(HookEvent::ActivationEnd) => state_machine.end_activation(),
                Some(HookEvent::Dismiss) => state_machine.dismiss(),
                None => TriggerCommand::None,
            };

            // Tick independently of incoming hook traffic. This keeps hold/timeout
            // behavior deterministic even when the input channel is continuously busy.
            let safety_command = state_machine.tick(elapsed_ms(clock_start));
            let cmd = prefer_safety_command(event_command, safety_command);
            last_tick = Instant::now();

            match cmd {
                TriggerCommand::None => {}
                TriggerCommand::ShowOverlay { origin } => {
                    let live_config = latest_config_or_cached(&app_handle, &current_config);
                    append_runtime_trace(&format!(
                        "trigger_loop.show_overlay {},{}",
                        origin.x, origin.y
                    ));
                    let foreground_exe = get_foreground_executable_name();
                    if let Some(ref exe_name) = foreground_exe {
                        if is_disabled_app(exe_name, &live_config.disabled_apps) {
                            info!("Suppressed overlay for disabled app: {}", exe_name);
                            recover_after_overlay_show_abort(
                                &mut state_machine,
                                &format!("trigger_loop.suppressed {}", exe_name),
                            );
                            continue;
                        }
                    }

                    // Resolve the action set for the current foreground app: a matching
                    // profile overrides the global actions, otherwise global is used.
                    active_actions = live_config.resolve_actions(foreground_exe.as_deref());
                    opened_group = None;
                    let mut resolved_config = live_config.clone();
                    resolved_config.actions = active_actions.clone();
                    // place_wheel picks the slot under the cursor among these.
                    state_machine.update_config(
                        resolved_config.trigger.hold_ms,
                        resolved_config.trigger.deadzone_px,
                        resolved_config.overlay.items,
                        resolved_config.overlay.radius_px,
                        directions_of(&active_actions),
                    );

                    info!("Show overlay at {:?}", origin);
                    set_overlay_active(true);
                    if !show_wheel(&app_handle, &mut state_machine, origin, &resolved_config, None) {
                        recover_after_overlay_show_abort(
                            &mut state_machine,
                            "trigger_loop.show_overlay.window_missing",
                        );
                    }
                }
                TriggerCommand::OpenGroup { direction, origin } => {
                    append_runtime_trace(&format!("trigger_loop.open_group {:?}", direction));
                    let Some(ActionConfig::Group { label, actions }) = active_actions.get(&direction).cloned()
                    else {
                        continue;
                    };
                    opened_group = Some(OpenedGroup {
                        label,
                        parent_actions: std::mem::replace(&mut active_actions, actions),
                    });
                    switch_wheel(
                        &app_handle, &mut state_machine, origin, &current_config, &active_actions, opened_group.as_ref(),
                    );
                }
                TriggerCommand::CloseGroup { origin } => {
                    append_runtime_trace("trigger_loop.close_group");
                    let Some(group) = opened_group.take() else {
                        continue;
                    };
                    active_actions = group.parent_actions;
                    switch_wheel(
                        &app_handle, &mut state_machine, origin, &current_config, &active_actions, None,
                    );
                }
                TriggerCommand::Repeat { direction } => {
                    append_runtime_trace(&format!("trigger_loop.repeat {:?}", direction));
                    if let Some(action) = active_actions.get(&direction) {
                        crate::runner::execute_action(action);
                    }
                    if let Some(window) = app_handle.get_webview_window("overlay") {
                        overlay::pulse_overlay_slot(&window, direction);
                    }
                }
                TriggerCommand::AdjustVolume { steps } => {
                    let value = if steps > 0 { SystemCommand::VolumeUp } else { SystemCommand::VolumeDown };
                    for _ in 0..steps.unsigned_abs() {
                        crate::runner::execute_action(&ActionConfig::System { label: String::new(), value });
                    }
                    let selected = state_machine.selected();
                    if let (Some(window), Some(direction)) = (app_handle.get_webview_window("overlay"), selected) {
                        overlay::pulse_overlay_slot(&window, direction);
                    }
                }
                TriggerCommand::UpdateSelection { selected } => {
                    append_runtime_trace(&format!("trigger_loop.update_selection {:?}", selected));
                    if let Some(window) = app_handle.get_webview_window("overlay") {
                        overlay::update_overlay_selection(&window, selected);
                    }
                }
                TriggerCommand::Execute { direction } => {
                    info!("Execute action for direction {:?}", direction);
                    append_runtime_trace(&format!("trigger_loop.execute {:?}", direction));
                    cleanup_visible_overlay(&app_handle, "trigger_loop.execute.cleanup");
                    if let Some(action) = active_actions.get(&direction) {
                        crate::runner::execute_action(action);
                    } else {
                        info!("No action configured for direction {:?}", direction);
                    }
                }
                TriggerCommand::Cancel => {
                    info!("Cancel trigger");
                    append_runtime_trace("trigger_loop.cancel");
                    cleanup_visible_overlay(&app_handle, "trigger_loop.cancel.cleanup");
                }
            }
        }
        });
}

pub(crate) fn drain_mouse_moves(
    initial: MouseEvent,
    rx: &mpsc::Receiver<HookEvent>,
) -> (MouseEvent, Option<HookEvent>) {
    let mut latest = initial;
    let mut pending = None;
    while let Ok(next) = rx.try_recv() {
        match next {
            HookEvent::Mouse(next_mouse) if next_mouse.kind == MouseEventKind::Move => {
                latest = next_mouse;
            }
            other => {
                pending = Some(other);
                break;
            }
        }
    }
    (latest, pending)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Direction;
    use crate::input::{Point, TriggerCommand, TriggerState};

    #[test]
    fn safety_tick_cancel_wins_over_regular_event_command() {
        let event_cmd = TriggerCommand::UpdateSelection {
            selected: Some(Direction::Up),
        };

        assert_eq!(
            prefer_safety_command(event_cmd, TriggerCommand::Cancel),
            TriggerCommand::Cancel
        );
    }

    #[test]
    fn regular_event_command_is_kept_when_tick_has_no_command() {
        let event_cmd = TriggerCommand::UpdateSelection {
            selected: Some(Direction::Up),
        };

        assert_eq!(
            prefer_safety_command(event_cmd.clone(), TriggerCommand::None),
            event_cmd
        );
    }

    #[test]
    fn recover_after_overlay_show_abort_resets_overlay_visible_state() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.update_config(180, 24.0, 8, 96.0, vec![Direction::Up]);
        let origin = Point { x: 100, y: 100 };

        sm.start_activation(origin, 10);
        assert_eq!(sm.tick(220), TriggerCommand::ShowOverlay { origin });
        assert!(matches!(sm.state(), TriggerState::OverlayVisible { .. }));

        recover_after_overlay_show_abort(&mut sm, "test.abort");

        assert_eq!(*sm.state(), TriggerState::Idle);
    }

    #[test]
    fn drain_mouse_moves_coalesces_consecutive_moves() {
        let (tx, rx) = mpsc::channel();
        for i in 1..=5 {
            tx.send(HookEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Move,
                x: i * 10,
                y: i * 20,
                timestamp_ms: i as u64,
                injected: false,
            }))
            .unwrap();
        }

        let initial = MouseEvent {
            kind: MouseEventKind::Move,
            x: 0,
            y: 0,
            timestamp_ms: 0,
            injected: false,
        };

        let (latest, pending) = drain_mouse_moves(initial, &rx);
        assert_eq!(latest.x, 50);
        assert_eq!(latest.y, 100);
        assert_eq!(latest.timestamp_ms, 5);
        assert!(pending.is_none());
    }

    #[test]
    fn drain_mouse_moves_stops_at_non_move_event() {
        let (tx, rx) = mpsc::channel();
        tx.send(HookEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Move,
            x: 10,
            y: 20,
            timestamp_ms: 1,
            injected: false,
        }))
        .unwrap();
        tx.send(HookEvent::ActivationEnd).unwrap();
        tx.send(HookEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Move,
            x: 99,
            y: 99,
            timestamp_ms: 2,
            injected: false,
        }))
        .unwrap();

        let initial = MouseEvent {
            kind: MouseEventKind::Move,
            x: 0,
            y: 0,
            timestamp_ms: 0,
            injected: false,
        };

        let (latest, pending) = drain_mouse_moves(initial, &rx);
        assert_eq!(latest.x, 10);
        assert_eq!(latest.y, 20);
        assert!(matches!(pending, Some(HookEvent::ActivationEnd)));
    }

    #[test]
    fn a_group_opens_only_when_its_wheel_would_show_something() {
        let group = |directions: &[Direction]| ActionConfig::Group {
            label: "g".into(),
            actions: directions
                .iter()
                .map(|d| (*d, ActionConfig::Hotkey { label: "h".into(), value: "ctrl+c".into() }))
                .collect(),
        };
        assert!(!opens_group(&group(&[]), 8));
        assert!(opens_group(&group(&[Direction::UpLeft]), 8));
        assert!(!opens_group(&group(&[Direction::UpLeft]), 4));
        assert!(opens_group(&group(&[Direction::UpLeft, Direction::Up]), 4));
    }
}
