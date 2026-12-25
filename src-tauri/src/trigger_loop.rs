use std::sync::mpsc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tracing::{error, info};

use crate::app::append_runtime_trace;
use crate::config::AppConfig;
use crate::foreground::{get_foreground_executable_name, is_disabled_app};
use crate::hook::{
    clear_trigger_capture, reset_mouse_states, set_overlay_active, start_mouse_hook, HookEvent,
};
use crate::input::{MouseEvent, MouseEventKind, TriggerCommand, TriggerStateMachine};
use crate::overlay::{self, OverlayOpening};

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

fn directions_of(
    actions: &std::collections::HashMap<crate::config::Direction, crate::config::ActionConfig>,
) -> Vec<crate::config::Direction> {
    actions.keys().copied().collect()
}

/// Directions holding a group with something in it.
fn group_directions_of(
    actions: &std::collections::HashMap<crate::config::Direction, crate::config::ActionConfig>,
) -> Vec<crate::config::Direction> {
    actions
        .iter()
        .filter(|(_, action)| {
            matches!(action, crate::config::ActionConfig::Group { actions, .. } if !actions.is_empty())
        })
        .map(|(direction, _)| *direction)
        .collect()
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
            state_machine.set_group_directions(group_directions_of(&active_actions));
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
                    let mut resolved_config = live_config.clone();
                    resolved_config.actions = active_actions.clone();

                    info!("Show overlay at {:?}", origin);
                    set_overlay_active(true);
                    if let Some(window) = app_handle.get_webview_window("overlay") {
                        overlay::show_overlay(&window, origin, &resolved_config, OverlayOpening::Wheel);
                    } else {
                        recover_after_overlay_show_abort(
                            &mut state_machine,
                            "trigger_loop.show_overlay.window_missing",
                        );
                    }
                }
                TriggerCommand::OpenGroup { direction, origin } => {
                    append_runtime_trace(&format!("trigger_loop.open_group {:?}", direction));
                    let Some(crate::config::ActionConfig::Group { actions, .. }) =
                        active_actions.remove(&direction)
                    else {
                        continue;
                    };
                    active_actions = actions;
                    let mut group_config = latest_config_or_cached(&app_handle, &current_config);
                    group_config.actions = active_actions.clone();
                    if let Some(window) = app_handle.get_webview_window("overlay") {
                        overlay::show_overlay(&window, origin, &group_config, OverlayOpening::Group);
                    }
                }
                TriggerCommand::UpdateSelection { selected } => {
                    let mut resolved_config = latest_config_or_cached(&app_handle, &current_config);
                    resolved_config.actions = active_actions.clone();
                    append_runtime_trace(&format!("trigger_loop.update_selection {:?}", selected));
                    if let Some(window) = app_handle.get_webview_window("overlay") {
                        overlay::update_overlay_selection(&window, &resolved_config, selected);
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
}
