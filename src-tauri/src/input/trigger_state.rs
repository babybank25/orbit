use super::direction::calculate_direction;
use super::mouse_event::{MouseButton, MouseEvent, MouseEventKind};
use crate::config::Direction;

/// Safety net for a release event the hook never delivered: the overlay closes
/// only after this long without any input, never while the user is active.
/// (A fixed cap since show closed the overlay under users still holding it.)
const MAX_OVERLAY_IDLE_MS: u64 = 30_000;

/// Toggle mode: how far beyond the item radius a click still counts as "on the
/// ring". Farther out nothing is selected and a click closes the overlay.
const TOGGLE_RING_MARGIN_PX: f64 = 32.0;

/// Hold mode: resting on a group this long opens its wheel. Short enough to feel
/// immediate, long enough to cross the slot on the way to another one.
const GROUP_DWELL_MS: u64 = 250;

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
        /// Loop-clock time of the last input seen while visible.
        last_activity_ms: u64,
        cursor: Point,
        /// Loop-clock time when `selected` last changed.
        selected_since_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TriggerCommand {
    None,
    ShowOverlay { origin: Point },
    UpdateSelection { selected: Option<Direction> },
    Execute { direction: Direction },
    /// Replace the wheel with the group's own, centred on the cursor.
    OpenGroup { direction: Direction, origin: Point },
    Cancel,
}

pub struct TriggerStateMachine {
    state: TriggerState,
    hold_ms: u64,
    deadzone_px: f64,
    items: u8,
    radius_px: f64,
    /// Toggle mode: press opens, release keeps the overlay, left click executes.
    toggle_mode: bool,
    active_directions: Vec<Direction>,
    /// Active directions that open a second wheel instead of running something.
    group_directions: Vec<Direction>,
}

/// State of a wheel that has just opened with the cursor at its centre.
fn opened_at(origin: Point, now_ms: u64) -> TriggerState {
    TriggerState::OverlayVisible {
        origin,
        selected: None,
        last_activity_ms: now_ms,
        cursor: origin,
        selected_since_ms: now_ms,
    }
}

impl TriggerStateMachine {
    pub fn new(hold_ms: u64, deadzone_px: f64, items: u8) -> Self {
        Self {
            state: TriggerState::Idle,
            hold_ms,
            deadzone_px,
            items,
            radius_px: 0.0,
            toggle_mode: false,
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
            group_directions: Vec::new(),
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
        radius_px: f64,
        active_directions: Vec<Direction>,
    ) {
        self.radius_px = radius_px;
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

    pub fn set_toggle_mode(&mut self, toggle_mode: bool) {
        self.toggle_mode = toggle_mode;
    }

    pub fn set_group_directions(&mut self, group_directions: Vec<Direction>) {
        self.group_directions = group_directions;
    }

    fn open_group(&mut self, direction: Direction, origin: Point, now_ms: u64) -> TriggerCommand {
        self.state = opened_at(origin, now_ms);
        TriggerCommand::OpenGroup { direction, origin }
    }

    /// Explicit close request (Esc): cancels a visible overlay, drops a pending one.
    pub fn dismiss(&mut self) -> TriggerCommand {
        let was_visible = matches!(self.state, TriggerState::OverlayVisible { .. });
        self.state = TriggerState::Idle;
        if was_visible {
            TriggerCommand::Cancel
        } else {
            TriggerCommand::None
        }
    }

    /// `timestamp_ms` is the trigger loop clock.
    pub fn start_activation(&mut self, origin: Point, timestamp_ms: u64) -> TriggerCommand {
        match self.state {
            TriggerState::Idle if self.toggle_mode => {
                self.state = opened_at(origin, timestamp_ms);
                TriggerCommand::ShowOverlay { origin }
            }
            TriggerState::Idle => {
                self.state = TriggerState::Pending {
                    started_at_ms: timestamp_ms,
                    origin,
                };
                TriggerCommand::None
            }
            // Pressing the trigger again closes a toggled-open overlay.
            TriggerState::OverlayVisible { .. } if self.toggle_mode => {
                self.state = TriggerState::Idle;
                TriggerCommand::Cancel
            }
            TriggerState::Pending { .. } | TriggerState::OverlayVisible { .. } => {
                TriggerCommand::None
            }
        }
    }

    /// Slot under a point, or None in the dead zone (and, in toggle mode,
    /// outside the ring).
    fn selection_at(&self, origin: Point, x: i32, y: i32) -> Option<Direction> {
        let dx = x - origin.x;
        let dy = y - origin.y;
        let distance = ((dx.pow(2) + dy.pow(2)) as f64).sqrt();
        if distance < self.deadzone_px {
            return None;
        }
        if self.toggle_mode && distance > self.radius_px + TOGGLE_RING_MARGIN_PX {
            return None;
        }
        let direction = calculate_direction(dx, dy, self.items);
        self.active_directions
            .contains(&direction)
            .then_some(direction)
    }

    pub fn end_activation(&mut self) -> TriggerCommand {
        match &self.state {
            TriggerState::Idle => TriggerCommand::None,
            TriggerState::Pending { .. } => {
                self.state = TriggerState::Idle;
                TriggerCommand::None
            }
            TriggerState::OverlayVisible { .. } if self.toggle_mode => TriggerCommand::None,
            TriggerState::OverlayVisible { selected, .. } => {
                let cmd = match *selected {
                    // Released before the group opened: there is nothing to run.
                    Some(direction) if !self.group_directions.contains(&direction) => {
                        TriggerCommand::Execute { direction }
                    }
                    _ => TriggerCommand::Cancel,
                };
                self.state = TriggerState::Idle;
                cmd
            }
        }
    }

    /// `now_ms` is the trigger loop clock; hook timestamps use another clock.
    pub fn handle_event(&mut self, event: &MouseEvent, now_ms: u64) -> TriggerCommand {
        let TriggerState::OverlayVisible { origin, selected, selected_since_ms, .. } = self.state else {
            return TriggerCommand::None;
        };
        match event.kind {
            // Toggle mode: left click executes the slot under the click; a click in
            // the center or outside the ring closes.
            MouseEventKind::ButtonDown(MouseButton::Left) if self.toggle_mode => {
                let target = self.selection_at(origin, event.x, event.y);
                self.state = TriggerState::Idle;
                match target {
                    Some(direction) if self.group_directions.contains(&direction) => {
                        self.open_group(direction, Point { x: event.x, y: event.y }, now_ms)
                    }
                    Some(direction) => TriggerCommand::Execute { direction },
                    None => TriggerCommand::Cancel,
                }
            }
            // Any other click while the overlay is up is an explicit escape.
            MouseEventKind::ButtonDown(_) => {
                self.state = TriggerState::Idle;
                TriggerCommand::Cancel
            }
            MouseEventKind::Move => {
                let new_selected = self.selection_at(origin, event.x, event.y);
                self.state = TriggerState::OverlayVisible {
                    origin,
                    selected: new_selected,
                    last_activity_ms: now_ms,
                    cursor: Point { x: event.x, y: event.y },
                    selected_since_ms: if selected == new_selected {
                        selected_since_ms
                    } else {
                        now_ms
                    },
                };
                if selected != new_selected {
                    TriggerCommand::UpdateSelection {
                        selected: new_selected,
                    }
                } else {
                    TriggerCommand::None
                }
            }
            _ => TriggerCommand::None,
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
                    self.state = opened_at(origin, current_time_ms);
                    TriggerCommand::ShowOverlay { origin }
                } else {
                    TriggerCommand::None
                }
            }
            TriggerState::OverlayVisible {
                selected: Some(direction),
                cursor,
                selected_since_ms,
                ..
            } if !self.toggle_mode
                && self.group_directions.contains(direction)
                && current_time_ms.saturating_sub(*selected_since_ms) >= GROUP_DWELL_MS =>
            {
                let (direction, cursor) = (*direction, *cursor);
                self.open_group(direction, cursor, current_time_ms)
            }
            TriggerState::OverlayVisible {
                last_activity_ms, ..
            } => {
                if current_time_ms.saturating_sub(*last_activity_ms) > MAX_OVERLAY_IDLE_MS {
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
            sm.handle_event(
                &MouseEvent {
                kind: MouseEventKind::Move,
                x: 100,
                y: 4,
                timestamp_ms: 230,
                injected: false,
            },
                230,
            ),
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
            sm.handle_event(
                &MouseEvent {
                kind: MouseEventKind::Move,
                x: 100,
                y: 55,
                timestamp_ms: 230,
                injected: false,
            },
                230,
            ),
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
            sm.handle_event(
                &MouseEvent {
                kind: MouseEventKind::Move,
                x: 100,
                y: 196,
                timestamp_ms: 230,
                injected: false,
            },
                230,
            ),
            TriggerCommand::None
        );
        assert_eq!(sm.end_activation(), TriggerCommand::Cancel);
    }

    fn move_to(x: i32, y: i32) -> MouseEvent {
        // Hook timestamps run on a different clock than the loop; keep it
        // deliberately unrelated so tests catch any clock mixing.
        MouseEvent {
            kind: MouseEventKind::Move,
            x,
            y,
            timestamp_ms: 5,
            injected: false,
        }
    }

    fn button_down() -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::ButtonDown(crate::input::MouseButton::Left),
            x: 0,
            y: 0,
            timestamp_ms: 5,
            injected: false,
        }
    }

    #[test]
    fn overlay_stays_open_while_user_keeps_moving() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        let origin = Point { x: 100, y: 100 };
        sm.start_activation(origin, 40);
        assert_eq!(sm.tick(220), TriggerCommand::ShowOverlay { origin });
        let mut t = 220;
        while t < 60_220 {
            t += 1_000;
            let _ = sm.handle_event(&move_to(100 + (t % 7) as i32, 40), t);
            assert_eq!(sm.tick(t), TriggerCommand::None, "cancelled at loop time {t}");
        }
        assert!(matches!(sm.state(), TriggerState::OverlayVisible { .. }));
    }

    #[test]
    fn overlay_cancels_after_idle_cap() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.start_activation(Point { x: 10, y: 20 }, 40);
        let _ = sm.tick(220);
        assert_eq!(sm.tick(220 + MAX_OVERLAY_IDLE_MS), TriggerCommand::None);
        assert_eq!(sm.tick(220 + MAX_OVERLAY_IDLE_MS + 1), TriggerCommand::Cancel);
        assert_eq!(*sm.state(), TriggerState::Idle);
    }

    #[test]
    fn button_down_while_visible_cancels() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.start_activation(Point { x: 10, y: 20 }, 40);
        let _ = sm.tick(220);
        assert_eq!(sm.handle_event(&button_down(), 300), TriggerCommand::Cancel);
        assert_eq!(*sm.state(), TriggerState::Idle);
    }

    #[test]
    fn button_down_while_pending_is_ignored() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.start_activation(Point { x: 10, y: 20 }, 40);
        assert_eq!(sm.handle_event(&button_down(), 50), TriggerCommand::None);
        assert!(matches!(sm.state(), TriggerState::Pending { .. }));
    }

    fn toggle_sm() -> TriggerStateMachine {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.update_config(180, 24.0, 8, 96.0, all_directions());
        sm.set_toggle_mode(true);
        sm
    }

    fn click_at(button: crate::input::MouseButton, x: i32, y: i32) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::ButtonDown(button),
            x,
            y,
            timestamp_ms: 5,
            injected: false,
        }
    }

    #[test]
    fn toggle_press_shows_overlay_immediately() {
        let mut sm = toggle_sm();
        let origin = Point { x: 500, y: 500 };
        assert_eq!(sm.start_activation(origin, 40), TriggerCommand::ShowOverlay { origin });
        assert!(matches!(sm.state(), TriggerState::OverlayVisible { .. }));
    }

    #[test]
    fn toggle_release_keeps_overlay_open() {
        let mut sm = toggle_sm();
        sm.start_activation(Point { x: 500, y: 500 }, 40);
        let _ = sm.handle_event(&move_to(500, 400), 60);
        assert_eq!(sm.end_activation(), TriggerCommand::None);
        assert!(matches!(sm.state(), TriggerState::OverlayVisible { .. }));
    }

    #[test]
    fn toggle_left_click_on_slot_executes_it() {
        let mut sm = toggle_sm();
        sm.start_activation(Point { x: 500, y: 500 }, 40);
        sm.end_activation();
        assert_eq!(
            sm.handle_event(&click_at(crate::input::MouseButton::Left, 500, 404), 90),
            TriggerCommand::Execute { direction: Direction::Up }
        );
        assert_eq!(*sm.state(), TriggerState::Idle);
    }

    #[test]
    fn toggle_left_click_in_center_closes() {
        let mut sm = toggle_sm();
        sm.start_activation(Point { x: 500, y: 500 }, 40);
        sm.end_activation();
        assert_eq!(
            sm.handle_event(&click_at(crate::input::MouseButton::Left, 505, 495), 90),
            TriggerCommand::Cancel
        );
        assert_eq!(*sm.state(), TriggerState::Idle);
    }

    #[test]
    fn toggle_left_click_outside_ring_closes() {
        let mut sm = toggle_sm();
        sm.start_activation(Point { x: 500, y: 500 }, 40);
        sm.end_activation();
        // radius 96 + 32 margin = 128: 140 px up is outside the ring.
        assert_eq!(
            sm.handle_event(&click_at(crate::input::MouseButton::Left, 500, 360), 90),
            TriggerCommand::Cancel
        );
    }

    #[test]
    fn toggle_move_outside_ring_clears_selection() {
        let mut sm = toggle_sm();
        sm.start_activation(Point { x: 500, y: 500 }, 40);
        assert_eq!(
            sm.handle_event(&move_to(500, 404), 60),
            TriggerCommand::UpdateSelection { selected: Some(Direction::Up) }
        );
        assert_eq!(
            sm.handle_event(&move_to(500, 360), 70),
            TriggerCommand::UpdateSelection { selected: None }
        );
    }

    #[test]
    fn toggle_right_click_closes() {
        let mut sm = toggle_sm();
        sm.start_activation(Point { x: 500, y: 500 }, 40);
        sm.end_activation();
        assert_eq!(
            sm.handle_event(&click_at(crate::input::MouseButton::Right, 500, 404), 90),
            TriggerCommand::Cancel
        );
    }

    #[test]
    fn toggle_trigger_again_closes() {
        let mut sm = toggle_sm();
        sm.start_activation(Point { x: 500, y: 500 }, 40);
        sm.end_activation();
        assert_eq!(sm.start_activation(Point { x: 510, y: 510 }, 90), TriggerCommand::Cancel);
        assert_eq!(*sm.state(), TriggerState::Idle);
    }

    #[test]
    fn dismiss_closes_visible_overlay_in_any_mode() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.start_activation(Point { x: 10, y: 20 }, 40);
        let _ = sm.tick(220);
        assert_eq!(sm.dismiss(), TriggerCommand::Cancel);
        assert_eq!(*sm.state(), TriggerState::Idle);
        assert_eq!(sm.dismiss(), TriggerCommand::None);
    }

    #[test]
    fn hold_mode_far_flick_still_selects() {
        let mut sm = TriggerStateMachine::new(180, 24.0, 8);
        sm.update_config(180, 24.0, 8, 96.0, all_directions());
        sm.start_activation(Point { x: 500, y: 500 }, 40);
        let _ = sm.tick(220);
        assert_eq!(
            sm.handle_event(&move_to(500, 100), 230),
            TriggerCommand::UpdateSelection { selected: Some(Direction::Up) }
        );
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
                let _ = sm.handle_event(
                &MouseEvent {
                    kind: MouseEventKind::Move,
                    x: 0,
                    y: -200,
                    timestamp_ms: 210,
                    injected: false,
                },
                210,
            );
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
            let _ = sm.handle_event(
                &MouseEvent {
                kind: MouseEventKind::Move,
                x: dx,
                y: dy,
                timestamp_ms: 210,
                injected: false,
            },
                210,
            );
            prop_assert_eq!(sm.end_activation(), TriggerCommand::Cancel);
        }

        // Feature: orbit-stabilization, Property 9 Overlay timeout emits cancel
        #[test]
        fn prop_overlay_timeout(dt in 0u64..60_000) {
            let mut sm = TriggerStateMachine::new(100, 24.0, 8);
            let origin = Point { x: 1, y: 2 };
            sm.start_activation(origin, 0);
            prop_assert_eq!(sm.tick(200), TriggerCommand::ShowOverlay { origin });
            // No input since show, so idle time == dt; cancel iff dt > MAX_OVERLAY_IDLE_MS
            let cmd = sm.tick(200 + dt);
            if dt > MAX_OVERLAY_IDLE_MS {
                prop_assert_eq!(cmd, TriggerCommand::Cancel);
                prop_assert!(matches!(sm.state(), TriggerState::Idle));
            } else {
                prop_assert_eq!(cmd, TriggerCommand::None);
            }
        }
    }

    fn mouse(kind: MouseEventKind, x: i32, y: i32) -> MouseEvent {
        MouseEvent { kind, x, y, timestamp_ms: 0, injected: false }
    }

    /// An open wheel at 100,100 with a group on the right and an action on the left.
    fn wheel_with_group(toggle: bool) -> TriggerStateMachine {
        let mut sm = TriggerStateMachine::new(100, 20.0, 8);
        sm.update_config(100, 20.0, 8, 96.0, vec![Direction::Left, Direction::Right]);
        sm.set_group_directions(vec![Direction::Right]);
        sm.set_toggle_mode(toggle);
        sm.start_activation(Point { x: 100, y: 100 }, 0);
        sm.tick(100);
        sm
    }

    #[test]
    fn hold_opens_a_group_after_resting_on_it() {
        let mut sm = wheel_with_group(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 180, 100), 1000);
        sm.handle_event(&mouse(MouseEventKind::Move, 190, 100), 1200);
        assert_eq!(sm.tick(1249), TriggerCommand::None);
        let origin = Point { x: 190, y: 100 };
        assert_eq!(
            sm.tick(1250),
            TriggerCommand::OpenGroup { direction: Direction::Right, origin }
        );
        // The new wheel starts with nothing selected: releasing cancels.
        sm.set_group_directions(Vec::new());
        assert_eq!(sm.tick(2000), TriggerCommand::None);
        assert_eq!(sm.end_activation(), TriggerCommand::Cancel);
    }

    #[test]
    fn hold_measures_directions_from_the_group_wheel_centre() {
        let mut sm = wheel_with_group(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 190, 100), 1000);
        sm.tick(1250);
        sm.set_group_directions(Vec::new());
        sm.handle_event(&mouse(MouseEventKind::Move, 130, 100), 1300);
        assert_eq!(
            sm.end_activation(),
            TriggerCommand::Execute { direction: Direction::Left }
        );
    }

    #[test]
    fn hold_release_on_an_unopened_group_cancels() {
        let mut sm = wheel_with_group(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 190, 100), 1000);
        assert_eq!(sm.end_activation(), TriggerCommand::Cancel);
    }

    #[test]
    fn resting_on_a_plain_action_opens_nothing() {
        let mut sm = wheel_with_group(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 10, 100), 1000);
        assert_eq!(sm.tick(5000), TriggerCommand::None);
    }

    #[test]
    fn toggle_opens_a_group_by_click_only() {
        let mut sm = wheel_with_group(true);
        sm.handle_event(&mouse(MouseEventKind::Move, 190, 100), 1000);
        assert_eq!(sm.tick(5000), TriggerCommand::None);
        let origin = Point { x: 190, y: 100 };
        assert_eq!(
            sm.handle_event(&mouse(MouseEventKind::ButtonDown(MouseButton::Left), 190, 100), 5100),
            TriggerCommand::OpenGroup { direction: Direction::Right, origin }
        );
        assert!(matches!(sm.state(), TriggerState::OverlayVisible { .. }));
    }
}
