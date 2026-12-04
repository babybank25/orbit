# Toggle Activation Mode + Running-App Picker for Disabled Apps — Design

Date: 2026-12-04 · Status: approved in conversation (user: "ลุย", picked option A: open instantly)

## Intent
Holding the trigger while aiming is tiring for some users. An optional **toggle** mode opens the ring with one press and keeps it open; the user aims freely and confirms with a left click. Separately, adding a disabled app should not require knowing its .exe name.

## Toggle mode (behaviour)
- Setting: `trigger.trigger_type` gains `toggle` (existing values: `hold_to_open`, the default, unchanged).
- Press the activation trigger → ring shows immediately (no `hold_ms` wait). Releasing the trigger keeps it open.
- Moving highlights a slot only. **Left click on a slot executes it.**
- Close without running: left click in the center dead zone, left click outside the ring, right/middle/X click, Esc, pressing the activation trigger again, or the existing 30 s idle cap.
- Outside the ring = farther than `radius_px + 32` from the origin; no slot is highlighted there (toggle mode only; hold mode keeps unlimited flick distance).
- Every click while the ring is up stays swallowed (never reaches the app below).
- Hub idle text: "Click to close" in toggle mode, "Release to cancel" in hold mode.
- User accepted (option A): in toggle mode a quick Alt+right-click never reaches apps; apps that need it go in Disabled Applications.

## Implementation notes
- `TriggerStateMachine`: `set_toggle_mode(bool)`; `update_config` now stores `radius_px`; `start_activation` in toggle mode returns `ShowOverlay` directly (or `Cancel` when already visible); `end_activation` keeps a toggle overlay open; `ButtonDown(Left)` executes the slot under the click point; new `dismiss()` for Esc.
- Hook: while the overlay is visible, a button-down is forwarded and blocked before trigger matching, so a second trigger press cannot start a new activation; Esc key-down while visible is swallowed and sent as `HookEvent::Dismiss` (applies to hold mode too: harmless escape).
- `OverlayPayload.toggle_mode` drives the hub text.
- Settings → Trigger Settings: "Mode" select (Hold / Toggle); Hold Duration is disabled in toggle mode.

## Running-app picker in "Disable Application"
- The dialog lists running apps with a visible window (existing `list_running_apps` command): exe + window title. Click a row to add it. Rows already disabled are dimmed. Typing filters the list; typing a name manually still works.

## Approaches considered
- Toggle as a new `TriggerType` variant (chosen: the field already exists for exactly this, serde default keeps old configs valid) vs a new boolean field (redundant with `trigger_type`).
- Picker: inline list in the dialog (chosen, one click) vs reusing the multi-select profile picker modal (stacked modals, two clicks).

## Non-goals
Hybrid release-to-execute in toggle mode; mode per profile.
