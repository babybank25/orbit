use super::direction::calculate_direction;
use super::mouse_event::{MouseEvent, MouseEventKind};
use crate::config::Direction;

const MAX_OVERLAY_VISIBLE_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TriggerState {
    Idle,
    Pending {
        started_at_ms: u64,
        origin: Point,
    },
    OverlayVisible {
        origin: Point,
        selected: Option<Direction>,
        shown_at_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TriggerCommand {
    None,
    ShowOverlay { origin: Point },
    UpdateSelection { selected: Option<Direction> },
    Execute { direction: Direction },
    Cancel,
}

pub struct TriggerStateMachine {
    state: TriggerState,
    hold_ms: u64,
    deadzone_px: f64,
    items: u8,
    active_directions: Vec<Direction>,
}

impl TriggerStateMachine {
    pub fn new(hold_ms: u64, deadzone_px: f64, items: u8) -> Self {
        Self {
            state: TriggerState::Idle,
            hold_ms,
            deadzone_px,
            items,
            active_directions: vec![
                Direction::Up,
                Direction::UpRight,
                Direction::Right,
                Direction::DownRight,
                Direction::Down,
                Direction::DownLeft,
                Direction::Left,
                Direction::UpLeft,
            ],
        }
    }

    pub fn state(&self) -> &TriggerState {
        &self.state
    }

    pub fn update_config(
        &mut self,
        hold_ms: u64,
        deadzone_px: f64,
        items: u8,
        _radius_px: f64,
        active_directions: Vec<Direction>,
    ) {
        self.hold_ms = hold_ms;
        self.deadzone_px = deadzone_px;
        self.items = items;
        self.active_directions = active_directions;
    }

    pub fn hold_ms(&self) -> u64 {
        self.hold_ms
    }

    pub fn deadzone_px(&self) -> f64 {
        self.deadzone_px
    }

    pub fn items(&self) -> u8 {
        self.items
    }

    pub fn reset_to_idle(&mut self) {
        self.state = TriggerState::Idle;
    }

    pub fn start_activation(&mut self, origin: Point, timestamp_ms: u64) -> TriggerCommand {
        match self.state {
            TriggerState::Idle => {
                self.state = TriggerState::Pending {
                    started_at_ms: timestamp_ms,
                    origin,
                };
            }
            TriggerState::Pending { .. } | TriggerState::OverlayVisible { .. } => {}
        }
        TriggerCommand::None
    }

    pub fn end_activation(&mut self) -> TriggerCommand {
        match &self.state {
            TriggerState::Idle => TriggerCommand::None,
            TriggerState::Pending { .. } => {
                self.state = TriggerState::Idle;
                TriggerCommand::None
            }
            TriggerState::OverlayVisible { selected, .. } => {
                let cmd = if let Some(direction) = *selected {
                    TriggerCommand::Execute { direction }
                } else {
                    TriggerCommand::Cancel
                };
                self.state = TriggerState::Idle;
                cmd
            }
        }
    }

    pub fn handle_event(&mut self, event: &MouseEvent) -> TriggerCommand {
        match &mut self.state {
            TriggerState::Idle | TriggerState::Pending { .. } => TriggerCommand::None,
            TriggerState::OverlayVisible {
                origin, selected, ..
            } => match event.kind {
                MouseEventKind::Move => {
                    let dx = event.x - origin.x;
                    let dy = event.y - origin.y;
                    let distance = ((dx.pow(2) + dy.pow(2)) as f64).sqrt();
                    let new_selected = if distance < self.deadzone_px {
                        None
                    } else {
                        let direction = calculate_direction(dx, dy, self.items);
                        self.active_directions
                            .contains(&direction)
                            .then_some(direction)
                    };
                    if *selected != new_selected {
                        *selected = new_selected;
                        TriggerCommand::UpdateSelection {
                            selected: new_selected,
                        }
                    } else {
                        TriggerCommand::None
                    }
                }
                _ => TriggerCommand::None,
            },
        }
    }

    pub fn tick(&mut self, current_time_ms: u64) -> TriggerCommand {
        match &self.state {
            TriggerState::Idle => TriggerCommand::None,
            TriggerState::Pending {
                started_at_ms,
                origin,
            } => {
                if current_time_ms.saturating_sub(*started_at_ms) >= self.hold_ms {
                    let origin = *origin;
                    self.state = TriggerState::OverlayVisible {
                        origin,
                        selected: None,
                        shown_at_ms: current_time_ms,
                    };
                    TriggerCommand::ShowOverlay { origin }
                } else {
                    TriggerCommand::None
                }
            }
            TriggerState::OverlayVisible { shown_at_ms, .. } => {
                if current_time_ms.saturating_sub(*shown_at_ms) > MAX_OVERLAY_VISIBLE_MS {
                    self.state = TriggerState::Idle;
                    TriggerCommand::Cancel
                } else {
                    TriggerCommand::None
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_release_before_hold_cancels_pending() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        let origin = Point { x: 100, y: 100 };

        assert_eq!(sm.start_activation(origin, 10), TriggerCommand::None);
        assert_eq!(sm.end_activation(), TriggerCommand::None);
        assert_eq!(*sm.state(), TriggerState::Idle);
    }

    #[test]
    fn activation_release_executes_selected_direction() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        let origin = Point { x: 100, y: 100 };

        sm.start_activation(origin, 10);
        assert_eq!(sm.tick(220), TriggerCommand::ShowOverlay { origin });
        assert_eq!(
            sm.handle_event(&MouseEvent {
                kind: MouseEventKind::Move,
                x: 100,
                y: 4,
                timestamp_ms: 230,
                injected: false,
            }),
            TriggerCommand::UpdateSelection {
                selected: Some(Direction::Up)
            }
        );
        assert_eq!(
            sm.end_activation(),
            TriggerCommand::Execute {
                direction: Direction::Up
            }
        );
        assert_eq!(*sm.state(), TriggerState::Idle);
    }

    #[test]
    fn drag_past_deadzone_selects_direction_without_exact_item_hit() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.update_config(180, 24.0, 8, 96.0, vec![Direction::Up]);
        let origin = Point { x: 100, y: 100 };

        sm.start_activation(origin, 10);
        assert_eq!(sm.tick(220), TriggerCommand::ShowOverlay { origin });
        assert_eq!(
            sm.handle_event(&MouseEvent {
                kind: MouseEventKind::Move,
                x: 100,
                y: 55,
                timestamp_ms: 230,
                injected: false,
            }),
            TriggerCommand::UpdateSelection {
                selected: Some(Direction::Up)
            }
        );
    }

    #[test]
    fn updates_state_machine_config_at_runtime() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.update_config(
            500,
            40.0,
            4,
            118.0,
            vec![
                Direction::Up,
                Direction::Right,
                Direction::Down,
                Direction::Left,
            ],
        );
        assert_eq!(sm.hold_ms(), 500);
        assert_eq!(sm.deadzone_px(), 40.0);
        assert_eq!(sm.items(), 4);
    }

    #[test]
    fn empty_action_slot_is_not_selected_or_executed() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.update_config(180, 24.0, 8, 96.0, vec![Direction::Up]);
        let origin = Point { x: 100, y: 100 };

        sm.start_activation(origin, 10);
        assert_eq!(sm.tick(220), TriggerCommand::ShowOverlay { origin });
        assert_eq!(
            sm.handle_event(&MouseEvent {
                kind: MouseEventKind::Move,
                x: 100,
                y: 196,
                timestamp_ms: 230,
                injected: false,
            }),
            TriggerCommand::None
        );
        assert_eq!(sm.end_activation(), TriggerCommand::Cancel);
    }

    #[test]
    fn overlay_times_out_and_cancels() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.start_activation(Point { x: 10, y: 20 }, 1_000);
        let _ = sm.tick(1_200);
        let cmd = sm.tick(6_201);
        assert_eq!(cmd, TriggerCommand::Cancel);
        assert_eq!(*sm.state(), TriggerState::Idle);
    }

    use proptest::prelude::*;

    fn all_directions() -> Vec<Direction> {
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

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(200))]

        // Feature: orbit-stabilization, Property 1 Pending lifecycle (hold shows at origin, early release returns to idle)
        #[test]
        fn prop_hold_shows_overlay_at_origin(
            x in -5_000i32..5_000,
            y in -5_000i32..5_000,
            hold in 50u64..2_000,
            extra in 0u64..2_000,
        ) {
            let mut sm = TriggerStateMachine::new(hold, 24.0, 8);
            let origin = Point { x, y };
            sm.start_activation(origin, 1_000);
            let cmd = sm.tick(1_000 + hold + extra);
            prop_assert_eq!(cmd, TriggerCommand::ShowOverlay { origin });
        }

        // Feature: orbit-stabilization, Property 1 Pending lifecycle (hold shows at origin, early release returns to idle)
        #[test]
        fn prop_early_release_returns_idle(
            x in -5_000i32..5_000,
            y in -5_000i32..5_000,
            hold in 50u64..2_000,
            before in 0u64..49,
        ) {
            let mut sm = TriggerStateMachine::new(hold, 24.0, 8);
            let origin = Point { x, y };
            sm.start_activation(origin, 1_000);
            // tick before hold elapses must not show overlay
            prop_assert_eq!(sm.tick(1_000 + before), TriggerCommand::None);
            prop_assert_eq!(sm.end_activation(), TriggerCommand::None);
            prop_assert!(matches!(sm.state(), TriggerState::Idle));
        }

        // Feature: orbit-stabilization, Property 2 Release resolution from overlay (execute iff a direction is selected)
        #[test]
        fn prop_release_resolution(select in any::<bool>()) {
            let mut sm = TriggerStateMachine::new(100, 24.0, 8);
            sm.update_config(100, 24.0, 8, 96.0, all_directions());
            let origin = Point { x: 0, y: 0 };
            sm.start_activation(origin, 0);
            prop_assert_eq!(sm.tick(200), TriggerCommand::ShowOverlay { origin });

            if select {
                // Drag straight up well past the deadzone → Direction::Up selected.
                let _ = sm.handle_event(&MouseEvent {
                    kind: MouseEventKind::Move,
                    x: 0,
                    y: -200,
                    timestamp_ms: 210,
                    injected: false,
                });
                prop_assert_eq!(
                    sm.end_activation(),
                    TriggerCommand::Execute { direction: Direction::Up }
                );
            } else {
                // No move past the deadzone → no selection → Cancel.
                prop_assert_eq!(sm.end_activation(), TriggerCommand::Cancel);
            }
            prop_assert!(matches!(sm.state(), TriggerState::Idle));
        }

        // Feature: orbit-stabilization, Property 3 Deadzone suppresses selection
        #[test]
        fn prop_deadzone_suppresses_selection(dx in -15i32..=15, dy in -15i32..=15) {
            let deadzone = 24.0_f64;
            // All generated points lie strictly inside the deadzone radius (max dist ~21.2).
            let mut sm = TriggerStateMachine::new(100, deadzone, 8);
            sm.update_config(100, deadzone, 8, 96.0, all_directions());
            let origin = Point { x: 0, y: 0 };
            sm.start_activation(origin, 0);
            let _ = sm.tick(200);
            // Move within the deadzone keeps selection None → release cancels.
            let _ = sm.handle_event(&MouseEvent {
                kind: MouseEventKind::Move,
                x: dx,
                y: dy,
                timestamp_ms: 210,
                injected: false,
            });
            prop_assert_eq!(sm.end_activation(), TriggerCommand::Cancel);
        }

        // Feature: orbit-stabilization, Property 9 Overlay timeout emits cancel
        #[test]
        fn prop_overlay_timeout(dt in 0u64..20_000) {
            let mut sm = TriggerStateMachine::new(100, 24.0, 8);
            let origin = Point { x: 1, y: 2 };
            sm.start_activation(origin, 0);
            prop_assert_eq!(sm.tick(200), TriggerCommand::ShowOverlay { origin });
            // shown_at_ms == 200; elapsed past timeout iff (200 + dt) - 200 > MAX_OVERLAY_VISIBLE_MS
            let cmd = sm.tick(200 + dt);
            if dt > MAX_OVERLAY_VISIBLE_MS {
                prop_assert_eq!(cmd, TriggerCommand::Cancel);
                prop_assert!(matches!(sm.state(), TriggerState::Idle));
            } else {
                prop_assert_eq!(cmd, TriggerCommand::None);
            }
        }
    }
}
