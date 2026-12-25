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

/// Toggle mode: clicks this soon after one wheel replaced another are the second
/// half of a double click, not a choice in the new wheel.
const SWITCH_GUARD_MS: u64 = 300;

/// Hold mode: how far the cursor has to move in a group that has just opened
/// under it before a slot is selected.
const GROUP_START_MOVE_PX: f64 = 10.0;

/// Hold mode: resting on the centre this long leaves a group. Longer than opening
/// one, because the centre is also where a release cancels.
const BACK_DWELL_MS: u64 = 500;

/// Volume repeats like a held key: a pause first, then steps.
const VOLUME_REPEAT_DELAY_MS: u64 = 400;
const VOLUME_REPEAT_INTERVAL_MS: u64 = 150;
/// Covers the whole range in 10% steps, and ends the repeat if the hook never
/// delivers the button release.
const MAX_VOLUME_REPEATS: u8 = 10;

/// The settings allow a dead zone of 0, but closing and going back need a centre.
const MIN_CENTRE_PX: f64 = 8.0;

/// Scroll distance of one wheel notch.
const SCROLL_NOTCH: i32 = 120;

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
        cursor: Point,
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
    /// Run the slot and leave the wheel open for the next press.
    Repeat { direction: Direction },
    /// Positive steps are louder.
    AdjustVolume { steps: i32 },
    /// Replace the wheel with the group's own, in the same place.
    OpenGroup { direction: Direction, origin: Point },
    /// Back from a group's wheel to the one it was opened from.
    CloseGroup { origin: Point },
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
    /// Active directions that toggle mode runs without closing the wheel.
    repeatable_directions: Vec<Direction>,
    /// Volume slots: repeat while the button is held and follow the scroll wheel.
    volume_directions: Vec<Direction>,
    /// The visible wheel belongs to a group.
    in_group: bool,
    /// Physical pixels per logical one where the wheel is drawn.
    scale: f64,
    held_volume: Option<HeldVolume>,
    /// Scroll distance not yet turned into a volume step.
    scroll_rest: i32,
    /// The selected slot was already used by scrolling on it.
    scrolled: bool,
    back: BackRest,
    /// When a click last replaced one wheel with another.
    switched_ms: Option<u64>,
    /// Hold mode: where the cursor rested when the group opened, until it moves.
    group_opened_at: Option<Point>,
}

/// The button is down on a volume slot.
#[derive(Debug, Clone, Copy)]
struct HeldVolume {
    direction: Direction,
    next_run_ms: u64,
    runs_left: u8,
}

/// Hold mode: leaving a group by resting on its centre. The group opens under the
/// cursor, so the cursor has to leave the centre before it counts.
#[derive(Debug, Clone, Copy, PartialEq)]
enum BackRest {
    NotLeftYet,
    Away,
    RestingSince(u64),
}

fn distance(from: Point, x: i32, y: i32) -> f64 {
    f64::from(x - from.x).hypot(f64::from(y - from.y))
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
            repeatable_directions: Vec::new(),
            volume_directions: Vec::new(),
            in_group: false,
            scale: 1.0,
            held_volume: None,
            scroll_rest: 0,
            scrolled: false,
            back: BackRest::NotLeftYet,
            switched_ms: None,
            group_opened_at: None,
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
        // The open wheel is still drawn with the slots it started with.
        if !matches!(self.state, TriggerState::OverlayVisible { .. }) {
            self.items = items;
        }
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

    pub fn set_repeatable_directions(&mut self, repeatable: Vec<Direction>, volume: Vec<Direction>) {
        self.repeatable_directions = repeatable;
        self.volume_directions = volume;
    }

    pub fn set_in_group(&mut self, in_group: bool) {
        self.in_group = in_group;
    }

    /// Slot currently under the cursor of a visible wheel.
    pub fn selected(&self) -> Option<Direction> {
        match self.state {
            TriggerState::OverlayVisible { selected, .. } => selected,
            _ => None,
        }
    }

    /// Tell where the wheel was really drawn and the scale of that monitor.
    pub fn place_wheel(&mut self, center: Point, scale: f64) {
        self.scale = scale;
        let TriggerState::OverlayVisible { cursor, .. } = self.state else {
            return;
        };
        let now_selected = self.selection_at(center, cursor.x, cursor.y);
        if let TriggerState::OverlayVisible { origin, selected, .. } = &mut self.state {
            *origin = center;
            *selected = now_selected;
        }
    }

    fn open_wheel(&mut self, origin: Point, cursor: Point, now_ms: u64) {
        self.held_volume = None;
        self.scroll_rest = 0;
        self.scrolled = false;
        self.back = if self.in_centre(origin, cursor.x, cursor.y) {
            BackRest::NotLeftYet
        } else {
            BackRest::Away
        };
        self.switched_ms = None;
        self.group_opened_at = None;
        self.state = TriggerState::OverlayVisible {
            origin,
            selected: None,
            last_activity_ms: now_ms,
            cursor,
            selected_since_ms: now_ms,
        };
    }

    fn open_group(
        &mut self,
        direction: Direction,
        origin: Point,
        cursor: Point,
        now_ms: u64,
    ) -> TriggerCommand {
        self.open_wheel(origin, cursor, now_ms);
        self.switched_ms = Some(now_ms);
        self.group_opened_at = (!self.toggle_mode).then_some(cursor);
        TriggerCommand::OpenGroup { direction, origin }
    }

    fn close_group(&mut self, origin: Point, cursor: Point, now_ms: u64) -> TriggerCommand {
        self.open_wheel(origin, cursor, now_ms);
        self.switched_ms = Some(now_ms);
        TriggerCommand::CloseGroup { origin }
    }

    fn in_centre(&self, origin: Point, x: i32, y: i32) -> bool {
        distance(origin, x, y) < self.deadzone_px.max(MIN_CENTRE_PX) * self.scale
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
                self.open_wheel(origin, origin, timestamp_ms);
                TriggerCommand::ShowOverlay { origin }
            }
            TriggerState::Idle => {
                self.state = TriggerState::Pending {
                    started_at_ms: timestamp_ms,
                    origin,
                    cursor: origin,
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
        if self.in_centre(origin, x, y) {
            return None;
        }
        if self.group_opened_at.is_some_and(|at| distance(at, x, y) < GROUP_START_MOVE_PX * self.scale) {
            return None;
        }
        let ring_edge = (self.radius_px + TOGGLE_RING_MARGIN_PX) * self.scale;
        if self.toggle_mode && distance(origin, x, y) > ring_edge {
            return None;
        }
        let direction = calculate_direction(x - origin.x, y - origin.y, self.items);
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
                    // Nothing to run when the group has not opened yet, or when
                    // scrolling has already set the volume.
                    Some(direction)
                        if !self.group_directions.contains(&direction) && !self.scrolled =>
                    {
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
        let at = Point { x: event.x, y: event.y };
        if let TriggerState::Pending { cursor, .. } = &mut self.state {
            if event.kind == MouseEventKind::Move {
                *cursor = at;
            }
            return TriggerCommand::None;
        }
        let TriggerState::OverlayVisible { origin, selected, last_activity_ms, .. } = &mut self.state
        else {
            return TriggerCommand::None;
        };
        *last_activity_ms = now_ms;
        let (origin, selected) = (*origin, *selected);
        match event.kind {
            MouseEventKind::ButtonDown(MouseButton::Left) if self.toggle_mode => {
                self.toggle_click(origin, at, now_ms)
            }
            // Any other click while the overlay is up is an explicit escape.
            MouseEventKind::ButtonDown(_) => {
                self.state = TriggerState::Idle;
                TriggerCommand::Cancel
            }
            MouseEventKind::ButtonUp(MouseButton::Left) => {
                self.held_volume = None;
                TriggerCommand::None
            }
            MouseEventKind::ButtonUp(_) => TriggerCommand::None,
            MouseEventKind::Move => self.move_cursor(origin, selected, at, now_ms),
            MouseEventKind::Wheel { delta } => self.scroll(selected, delta),
        }
    }

    /// A left click runs the slot under it. The centre of a group goes back; the
    /// centre of the main wheel and everything outside the ring closes.
    fn toggle_click(&mut self, origin: Point, at: Point, now_ms: u64) -> TriggerCommand {
        if self.switched_ms.is_some_and(|since| now_ms.saturating_sub(since) < SWITCH_GUARD_MS) {
            return TriggerCommand::None;
        }
        match self.selection_at(origin, at.x, at.y) {
            Some(direction) if self.group_directions.contains(&direction) => {
                self.open_group(direction, origin, at, now_ms)
            }
            Some(direction) if self.repeatable_directions.contains(&direction) => {
                self.held_volume = self.volume_directions.contains(&direction).then_some(HeldVolume {
                    direction,
                    next_run_ms: now_ms + VOLUME_REPEAT_DELAY_MS,
                    runs_left: MAX_VOLUME_REPEATS,
                });
                TriggerCommand::Repeat { direction }
            }
            Some(direction) => {
                self.state = TriggerState::Idle;
                TriggerCommand::Execute { direction }
            }
            None if self.in_group && self.in_centre(origin, at.x, at.y) => {
                self.close_group(origin, at, now_ms)
            }
            None => {
                self.state = TriggerState::Idle;
                TriggerCommand::Cancel
            }
        }
    }

    fn move_cursor(
        &mut self,
        origin: Point,
        previous: Option<Direction>,
        at: Point,
        now_ms: u64,
    ) -> TriggerCommand {
        let new_selected = self.selection_at(origin, at.x, at.y);
        if new_selected.is_some() {
            self.group_opened_at = None;
        }
        self.back = match (self.in_centre(origin, at.x, at.y), self.back) {
            (true, BackRest::Away) => BackRest::RestingSince(now_ms),
            (true, unchanged) => unchanged,
            (false, _) => BackRest::Away,
        };
        if let TriggerState::OverlayVisible { selected, cursor, selected_since_ms, .. } = &mut self.state {
            *cursor = at;
            if previous != new_selected {
                *selected = new_selected;
                *selected_since_ms = now_ms;
            }
        }
        if self.held_volume.is_some_and(|held| new_selected != Some(held.direction)) {
            self.held_volume = None;
        }
        if previous == new_selected {
            return TriggerCommand::None;
        }
        self.scroll_rest = 0;
        self.scrolled = false;
        TriggerCommand::UpdateSelection { selected: new_selected }
    }

    fn scroll(&mut self, selected: Option<Direction>, delta: i32) -> TriggerCommand {
        if !selected.is_some_and(|direction| self.volume_directions.contains(&direction)) {
            return TriggerCommand::None;
        }
        self.scroll_rest += delta;
        let steps = self.scroll_rest / SCROLL_NOTCH;
        if steps == 0 {
            return TriggerCommand::None;
        }
        self.scroll_rest %= SCROLL_NOTCH;
        self.scrolled = true;
        TriggerCommand::AdjustVolume { steps }
    }

    pub fn tick(&mut self, now_ms: u64) -> TriggerCommand {
        match self.state {
            TriggerState::Idle => TriggerCommand::None,
            TriggerState::Pending { started_at_ms, origin, cursor } => {
                if now_ms.saturating_sub(started_at_ms) < self.hold_ms {
                    return TriggerCommand::None;
                }
                self.open_wheel(origin, cursor, now_ms);
                TriggerCommand::ShowOverlay { origin }
            }
            TriggerState::OverlayVisible {
                origin, selected, last_activity_ms, cursor, selected_since_ms,
            } => {
                if let Some(held) = &mut self.held_volume {
                    if held.runs_left > 0 && now_ms >= held.next_run_ms {
                        held.runs_left -= 1;
                        held.next_run_ms = now_ms + VOLUME_REPEAT_INTERVAL_MS;
                        return TriggerCommand::Repeat { direction: held.direction };
                    }
                }
                if !self.toggle_mode {
                    if let Some(direction) = selected {
                        if self.group_directions.contains(&direction)
                            && now_ms.saturating_sub(selected_since_ms) >= GROUP_DWELL_MS
                        {
                            return self.open_group(direction, origin, cursor, now_ms);
                        }
                    }
                    if let (true, BackRest::RestingSince(since)) = (self.in_group, self.back) {
                        if now_ms.saturating_sub(since) >= BACK_DWELL_MS {
                            return self.close_group(origin, cursor, now_ms);
                        }
                    }
                }
                if now_ms.saturating_sub(last_activity_ms) > MAX_OVERLAY_IDLE_MS {
                    self.state = TriggerState::Idle;
                    return TriggerCommand::Cancel;
                }
                TriggerCommand::None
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
        let origin = Point { x: 100, y: 100 };
        assert_eq!(
            sm.tick(1250),
            TriggerCommand::OpenGroup { direction: Direction::Right, origin }
        );
        // The cursor already rests on one of the group's slots, which the user has
        // not chosen yet: a tremor selects nothing and releasing cancels.
        sm.set_group_directions(Vec::new());
        sm.place_wheel(origin, 1.0);
        assert_eq!(sm.selected(), None);
        assert_eq!(sm.handle_event(&mouse(MouseEventKind::Move, 193, 102), 1300), TriggerCommand::None);
        assert_eq!(sm.tick(2000), TriggerCommand::None);
        assert_eq!(sm.end_activation(), TriggerCommand::Cancel);
    }

    #[test]
    fn hold_selects_in_a_group_once_the_cursor_really_moves() {
        let mut sm = wheel_with_group(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 190, 100), 1000);
        sm.tick(1250);
        sm.set_group_directions(Vec::new());
        sm.place_wheel(Point { x: 100, y: 100 }, 1.0);
        assert_eq!(
            sm.handle_event(&mouse(MouseEventKind::Move, 170, 100), 1300),
            TriggerCommand::UpdateSelection { selected: Some(Direction::Right) }
        );
        assert_eq!(sm.end_activation(), TriggerCommand::Execute { direction: Direction::Right });
    }

    #[test]
    fn hold_goes_back_when_moving_straight_from_the_group_slot_to_the_centre() {
        let mut sm = wheel_with_group(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 190, 100), 1000);
        sm.tick(1250);
        sm.set_group_directions(Vec::new());
        sm.set_in_group(true);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 100), 1300);
        let origin = Point { x: 100, y: 100 };
        assert_eq!(sm.tick(1300 + BACK_DWELL_MS), TriggerCommand::CloseGroup { origin });
    }

    #[test]
    fn hold_measures_directions_from_the_group_wheel_centre() {
        let mut sm = wheel_with_group(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 190, 100), 1000);
        sm.tick(1250);
        sm.set_group_directions(Vec::new());
        sm.handle_event(&mouse(MouseEventKind::Move, 60, 100), 1300);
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
        let origin = Point { x: 100, y: 100 };
        assert_eq!(
            sm.handle_event(&mouse(MouseEventKind::ButtonDown(MouseButton::Left), 190, 100), 5100),
            TriggerCommand::OpenGroup { direction: Direction::Right, origin }
        );
        assert!(matches!(sm.state(), TriggerState::OverlayVisible { .. }));
    }

    /// An open wheel at 100,100: volume up on top, a track skip on the right.
    fn wheel_with_repeats(toggle: bool) -> TriggerStateMachine {
        let mut sm = TriggerStateMachine::new(100, 20.0, 8);
        sm.update_config(100, 20.0, 8, 96.0, vec![Direction::Up, Direction::Right, Direction::Down]);
        sm.set_repeatable_directions(vec![Direction::Up, Direction::Right], vec![Direction::Up]);
        sm.set_toggle_mode(toggle);
        sm.start_activation(Point { x: 100, y: 100 }, 0);
        sm.tick(100);
        sm
    }
    const LEFT_DOWN: MouseEventKind = MouseEventKind::ButtonDown(crate::input::MouseButton::Left);
    const LEFT_UP: MouseEventKind = MouseEventKind::ButtonUp(crate::input::MouseButton::Left);

    #[test]
    fn clicking_a_repeatable_slot_keeps_the_wheel_open() {
        let mut sm = wheel_with_repeats(true);
        for now in [200, 300, 400] {
            assert_eq!(
                sm.handle_event(&mouse(LEFT_DOWN, 100, 10), now),
                TriggerCommand::Repeat { direction: Direction::Up }
            );
            sm.handle_event(&mouse(LEFT_UP, 100, 10), now + 20);
        }
        assert!(matches!(sm.state(), TriggerState::OverlayVisible { .. }));
        assert_eq!(
            sm.handle_event(&mouse(LEFT_DOWN, 100, 190), 500),
            TriggerCommand::Execute { direction: Direction::Down }
        );
    }

    #[test]
    fn repeated_clicks_without_moving_count_as_activity() {
        let mut sm = wheel_with_repeats(true);
        sm.handle_event(&mouse(LEFT_DOWN, 100, 10), 29_000);
        sm.handle_event(&mouse(LEFT_UP, 100, 10), 29_050);
        assert_eq!(sm.tick(40_000), TriggerCommand::None);
    }

    #[test]
    fn holding_the_button_on_volume_repeats_until_release() {
        let mut sm = wheel_with_repeats(true);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 10), 190);
        sm.handle_event(&mouse(LEFT_DOWN, 100, 10), 200);
        assert_eq!(sm.tick(200 + VOLUME_REPEAT_DELAY_MS - 1), TriggerCommand::None);
        let due = 200 + VOLUME_REPEAT_DELAY_MS;
        assert_eq!(sm.tick(due), TriggerCommand::Repeat { direction: Direction::Up });
        assert_eq!(sm.tick(due + 1), TriggerCommand::None);
        assert_eq!(
            sm.tick(due + VOLUME_REPEAT_INTERVAL_MS),
            TriggerCommand::Repeat { direction: Direction::Up }
        );
        sm.handle_event(&mouse(LEFT_UP, 100, 10), due + VOLUME_REPEAT_INTERVAL_MS + 1);
        assert_eq!(sm.tick(due + 5_000), TriggerCommand::None);
    }

    #[test]
    fn leaving_the_volume_slot_stops_the_repeat() {
        let mut sm = wheel_with_repeats(true);
        sm.handle_event(&mouse(LEFT_DOWN, 100, 10), 200);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 100), 250);
        assert_eq!(sm.tick(2_000), TriggerCommand::None);
    }

    #[test]
    fn a_lost_button_release_cannot_repeat_for_ever() {
        let mut sm = wheel_with_repeats(true);
        sm.handle_event(&mouse(LEFT_DOWN, 100, 10), 200);
        let repeats = (201..20_000)
            .filter(|now| sm.tick(*now) != TriggerCommand::None)
            .count();
        assert!((1..=10).contains(&repeats), "{repeats} repeats");
    }

    #[test]
    fn holding_the_button_on_a_track_skip_runs_it_once() {
        let mut sm = wheel_with_repeats(true);
        assert_eq!(
            sm.handle_event(&mouse(LEFT_DOWN, 190, 100), 200),
            TriggerCommand::Repeat { direction: Direction::Right }
        );
        assert_eq!(sm.tick(3_000), TriggerCommand::None);
    }

    #[test]
    fn scrolling_over_a_volume_slot_adjusts_it_in_both_modes() {
        for toggle in [true, false] {
            let mut sm = wheel_with_repeats(toggle);
            sm.handle_event(&mouse(MouseEventKind::Move, 100, 10), 150);
            assert_eq!(
                sm.handle_event(&mouse(MouseEventKind::Wheel { delta: 120 }, 100, 10), 200),
                TriggerCommand::AdjustVolume { steps: 1 }
            );
            assert_eq!(
                sm.handle_event(&mouse(MouseEventKind::Wheel { delta: -120 }, 100, 10), 210),
                TriggerCommand::AdjustVolume { steps: -1 }
            );
            assert!(matches!(sm.state(), TriggerState::OverlayVisible { .. }));
        }
    }

    #[test]
    fn small_touchpad_scrolls_add_up_to_one_step() {
        let mut sm = wheel_with_repeats(true);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 10), 150);
        let scroll = mouse(MouseEventKind::Wheel { delta: 40 }, 100, 10);
        assert_eq!(sm.handle_event(&scroll, 200), TriggerCommand::None);
        assert_eq!(sm.handle_event(&scroll, 210), TriggerCommand::None);
        assert_eq!(sm.handle_event(&scroll, 220), TriggerCommand::AdjustVolume { steps: 1 });
    }

    #[test]
    fn scrolling_elsewhere_does_nothing() {
        let mut sm = wheel_with_repeats(true);
        sm.handle_event(&mouse(MouseEventKind::Move, 190, 100), 150);
        assert_eq!(
            sm.handle_event(&mouse(MouseEventKind::Wheel { delta: 120 }, 190, 100), 200),
            TriggerCommand::None
        );
    }

    #[test]
    fn clicking_the_centre_of_a_group_goes_back() {
        let mut sm = wheel_with_repeats(true);
        sm.set_in_group(true);
        assert_eq!(
            sm.handle_event(&mouse(LEFT_DOWN, 105, 100), 200),
            TriggerCommand::CloseGroup { origin: Point { x: 100, y: 100 } }
        );
        assert!(matches!(sm.state(), TriggerState::OverlayVisible { .. }));
    }

    #[test]
    fn clicking_outside_a_group_still_closes_everything() {
        let mut sm = wheel_with_repeats(true);
        sm.set_in_group(true);
        assert_eq!(sm.handle_event(&mouse(LEFT_DOWN, 100, 400), 200), TriggerCommand::Cancel);
    }

    #[test]
    fn hold_goes_back_after_returning_to_the_centre_and_resting() {
        let mut sm = wheel_with_repeats(false);
        sm.set_in_group(true);
        // The group opened under the cursor: staying there must not close it.
        assert_eq!(sm.tick(5_000), TriggerCommand::None);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 10), 5_100);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 100), 5_200);
        assert_eq!(sm.tick(5_200 + BACK_DWELL_MS - 1), TriggerCommand::None);
        assert_eq!(
            sm.tick(5_200 + BACK_DWELL_MS),
            TriggerCommand::CloseGroup { origin: Point { x: 100, y: 100 } }
        );
        assert_eq!(sm.tick(5_200 + 3 * BACK_DWELL_MS), TriggerCommand::None);
    }

    #[test]
    fn hold_does_not_go_back_from_the_main_wheel() {
        let mut sm = wheel_with_repeats(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 10), 200);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 100), 300);
        assert_eq!(sm.tick(3_000), TriggerCommand::None);
    }

    #[test]
    fn a_move_made_before_the_wheel_appears_selects_its_slot() {
        let mut sm = TriggerStateMachine::new(100, 20.0, 8);
        let origin = Point { x: 100, y: 100 };
        sm.start_activation(origin, 0);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 10), 50);
        assert_eq!(sm.tick(100), TriggerCommand::ShowOverlay { origin });
        sm.place_wheel(origin, 1.0);
        assert_eq!(sm.selected(), Some(Direction::Up));
        assert_eq!(sm.end_activation(), TriggerCommand::Execute { direction: Direction::Up });
    }

    #[test]
    fn distances_follow_the_monitor_scale() {
        let mut sm = toggle_sm();
        let origin = Point { x: 500, y: 500 };
        sm.start_activation(origin, 0);
        sm.place_wheel(origin, 2.0);
        // Slot centre at 96 logical px = 192 physical; dead zone 24 = 48.
        assert_eq!(
            sm.handle_event(&move_to(500, 308), 10),
            TriggerCommand::UpdateSelection { selected: Some(Direction::Up) }
        );
        assert_eq!(
            sm.handle_event(&move_to(500, 460), 20),
            TriggerCommand::UpdateSelection { selected: None }
        );
    }

    #[test]
    fn a_wheel_moved_off_the_screen_edge_selects_what_is_under_the_cursor() {
        let mut sm = toggle_sm();
        sm.start_activation(Point { x: 0, y: 500 }, 0);
        sm.place_wheel(Point { x: 142, y: 500 }, 1.0);
        assert_eq!(sm.selected(), None, "142 px is outside the ring");
        sm.place_wheel(Point { x: 100, y: 500 }, 1.0);
        assert_eq!(sm.selected(), Some(Direction::Left));
    }

    #[test]
    fn releasing_after_a_scroll_does_not_run_the_volume_slot_too() {
        let mut sm = wheel_with_repeats(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 10), 150);
        sm.handle_event(&mouse(MouseEventKind::Wheel { delta: -120 }, 100, 10), 200);
        assert_eq!(sm.end_activation(), TriggerCommand::Cancel);

        // Another slot chosen after the scroll runs as usual.
        let mut sm = wheel_with_repeats(false);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 10), 150);
        sm.handle_event(&mouse(MouseEventKind::Wheel { delta: -120 }, 100, 10), 200);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 190), 250);
        assert_eq!(sm.end_activation(), TriggerCommand::Execute { direction: Direction::Down });
    }

    #[test]
    fn fast_scrolling_keeps_every_notch() {
        let mut sm = wheel_with_repeats(true);
        sm.handle_event(&mouse(MouseEventKind::Move, 100, 10), 150);
        let mut scroll = |delta| sm.handle_event(&mouse(MouseEventKind::Wheel { delta }, 100, 10), 200);
        assert_eq!(scroll(360), TriggerCommand::AdjustVolume { steps: 3 });
        assert_eq!(scroll(-200), TriggerCommand::AdjustVolume { steps: -1 });
        assert_eq!(scroll(-40), TriggerCommand::AdjustVolume { steps: -1 });
    }

    #[test]
    fn a_dead_zone_of_zero_still_has_a_centre() {
        let mut sm = TriggerStateMachine::new(100, 0.0, 8);
        let origin = Point { x: 100, y: 100 };
        sm.start_activation(origin, 0);
        sm.tick(100);
        sm.place_wheel(origin, 1.0);
        assert_eq!(sm.end_activation(), TriggerCommand::Cancel);
    }

    #[test]
    fn an_open_wheel_keeps_its_number_of_slots() {
        let mut sm = toggle_sm();
        sm.start_activation(Point { x: 500, y: 500 }, 0);
        sm.update_config(180, 24.0, 4, 96.0, all_directions());
        assert_eq!(
            sm.handle_event(&click_at(crate::input::MouseButton::Left, 568, 432), 50),
            TriggerCommand::Execute { direction: Direction::UpRight }
        );
        sm.update_config(180, 24.0, 4, 96.0, all_directions());
        assert_eq!(sm.items(), 4);
    }

    #[test]
    fn a_double_click_on_a_group_does_not_run_the_slot_under_it() {
        let mut sm = wheel_with_group(true);
        sm.handle_event(&mouse(LEFT_DOWN, 190, 100), 1000);
        sm.set_group_directions(Vec::new());
        sm.place_wheel(Point { x: 100, y: 100 }, 1.0);
        assert_eq!(sm.selected(), Some(Direction::Right), "lit, because a click runs it");
        assert_eq!(sm.handle_event(&mouse(LEFT_DOWN, 190, 100), 1000 + SWITCH_GUARD_MS - 1), TriggerCommand::None);
        assert_eq!(
            sm.handle_event(&mouse(LEFT_DOWN, 190, 100), 1000 + SWITCH_GUARD_MS),
            TriggerCommand::Execute { direction: Direction::Right }
        );
    }

    #[test]
    fn a_double_click_on_the_centre_of_a_group_only_goes_back() {
        let mut sm = wheel_with_repeats(true);
        sm.set_in_group(true);
        let origin = Point { x: 100, y: 100 };
        assert_eq!(sm.handle_event(&mouse(LEFT_DOWN, 100, 100), 200), TriggerCommand::CloseGroup { origin });
        sm.set_in_group(false);
        assert_eq!(sm.handle_event(&mouse(LEFT_DOWN, 100, 100), 350), TriggerCommand::None);
        assert_eq!(sm.handle_event(&mouse(LEFT_DOWN, 100, 100), 900), TriggerCommand::Cancel);
    }
}
