# Orbit MVP Implementation Plan

## 0. Purpose of this document

This document is the implementation plan for **Orbit**, a lightweight Rust-based background utility that provides a system-wide radial command overlay triggered by a mouse gesture.

This plan is written for an AI coding agent. Follow it exactly. Do not expand scope unless explicitly instructed.

---

## 1. Product summary

### Working name

**Orbit**

### One-line product description

Orbit is a lightweight mouse-first command wheel that lets the user trigger common actions from anywhere on Windows.

### Core user flow

```text
User holds the configured mouse trigger
↓
A radial overlay appears around the cursor
↓
User drags toward a direction
↓
The selected action is highlighted
↓
User releases the trigger
↓
Orbit runs the action and hides the overlay
```

### Product goal

The goal is to reduce repetitive desktop friction:

- Open common apps faster.
- Open common URLs faster.
- Paste frequently used snippets faster.
- Send common hotkeys without remembering key combinations.
- Create a personal command layer that works across apps.

### Non-goal

Do not build a general automation platform in the MVP.

Orbit should feel like a fast, reliable utility, not a complex macro suite.

---

## 2. Target platform and constraints

### MVP platform

**Windows only.**

Do not implement macOS or Linux in the MVP.

### Runtime behavior

Orbit must:

- Start as a desktop app.
- Run quietly in the background.
- Show a tray icon.
- Listen for a global mouse trigger.
- Show a lightweight radial overlay near the cursor.
- Execute configured actions.
- Hide again immediately.
- Consume near-zero CPU while idle.

### User profile

Primary user:

- One person using it locally on their own Windows machine.
- Comfortable editing a config file during MVP.
- Wants speed, low resource usage, and low friction.
- Does not need accounts, cloud sync, analytics, marketplace, plugins, or polished onboarding yet.

### Design priorities

Order of priority:

1. Low-latency trigger feel.
2. Reliable cancellation.
3. Minimal CPU and memory overhead.
4. Simple configuration.
5. Clean internal architecture.
6. UI polish.

Do not prioritize animation, themes, plugin systems, or advanced settings until the core interaction is excellent.

---

## 3. Recommended technical direction

### Stack

Use:

- Rust
- Tauri v2
- TypeScript or plain JavaScript for the frontend
- Minimal CSS for overlay UI
- JSON config file for MVP settings
- Win32 APIs through the Rust `windows` crate for global mouse hooks and Windows-specific behavior

### Why this stack

Rust handles the system-level background utility work with low overhead.

Tauri gives a convenient way to build:

- A tray app
- A transparent overlay window
- A later settings window
- Rust-to-frontend communication

The MVP should keep most logic in Rust. The frontend should be dumb and mostly render state.

### Important architecture rule

Do not put core behavior in the web frontend.

The frontend may render:

- Overlay visibility
- Center position
- Menu items
- Selected direction

The Rust backend must own:

- Input hook
- Trigger state machine
- Config loading
- Active app detection
- Action execution
- Error handling
- Logging

---

## 4. MVP scope

### Must build in MVP

1. Tauri app shell.
2. Tray icon with:
   - Show config path
   - Reload config
   - Quit
3. JSON config loading.
4. Global mouse hook.
5. Trigger state machine.
6. Transparent radial overlay window.
7. 4-way or 8-way radial selection.
8. Actions:
   - Open URL
   - Open app/path
   - Open folder
   - Paste text
   - Send hotkey
9. Disabled apps list.
10. Logging to local file.
11. Unit tests for config parsing and trigger state machine.

### Should build only if easy after MVP is stable

- Basic settings window.
- App-specific profiles.
- Custom icons.
- Start on boot.
- Import/export config.
- More visual themes.

### Must not build in MVP

- Account system.
- Cloud sync.
- Plugin marketplace.
- AI features.
- Auto updater.
- Complex macro editor.
- Nested radial menus.
- Multi-step workflows.
- Analytics.
- Telemetry.
- Cross-platform support.

---

## 5. UX specification

### Default trigger

Default trigger for MVP:

```text
left_mouse_button + right_mouse_button hold
```

Default timing:

```text
hold_ms = 180
deadzone_px = 24
radius_px = 96
selection_hysteresis_px = 8
```

### Trigger behavior

1. When left and right mouse buttons are both held:
   - Start pending trigger timer.
2. If both remain held for `hold_ms`:
   - Show radial overlay.
   - Record origin cursor position.
3. While visible:
   - Track cursor movement.
   - Calculate selected direction from origin to current position.
   - If cursor distance is under `deadzone_px`, selected direction is `None`.
4. On trigger release:
   - If selected direction is `Some(direction)`, execute that action.
   - If selected direction is `None`, cancel.
   - Hide overlay.
5. Pressing Escape cancels overlay if keyboard handling is implemented.

### Important trigger caveat

Left+right mouse trigger can conflict with normal app behavior.

For MVP:

- Support it because it is the intended interaction.
- Also design the config schema so another trigger can be added later.
- Add disabled apps support immediately.
- Do not attempt to solve every click-through edge case in the first pass.

### Cancellation behavior

Cancel if:

- User releases while cursor is inside deadzone.
- User releases before `hold_ms`.
- Current foreground app is disabled.
- Config has no action for selected direction.
- Hook or overlay fails.

Cancellation should hide overlay and do nothing.

### Overlay behavior

Overlay should:

- Appear centered on the trigger origin.
- Be transparent outside the radial menu.
- Be always on top.
- Avoid taskbar entry.
- Avoid stealing focus where practical.
- Render 4 or 8 items.
- Highlight selected item.
- Show label text.
- Hide immediately after action or cancellation.

MVP visual style:

- Dark translucent circular background.
- Center cancel zone.
- Directional wedge or item circles.
- Simple text labels.
- No complex animation required.

### Radial menu layout

Support 8 directions:

```text
up
up_right
right
down_right
down
down_left
left
up_left
```

For MVP, if config only defines 4 directions, render only:

```text
up
right
down
left
```

### Direction calculation

Use vector from origin to current cursor:

```text
dx = current_x - origin_x
dy = current_y - origin_y
distance = sqrt(dx^2 + dy^2)
```

If `distance < deadzone_px`, selected direction is `None`.

Otherwise:

- Convert angle to degrees.
- Map angle into 4 or 8 sectors.
- Use screen coordinates where positive y means down.
- Keep this logic pure and unit-tested.

---

## 6. Configuration specification

### Config file location

Use a predictable local config path.

Preferred path:

```text
%APPDATA%/Orbit/config.json
```

Also create:

```text
%APPDATA%/Orbit/logs/orbit.log
```

If config does not exist, create a default config on first run.

### Config principles

- Config should be human-editable JSON.
- Unknown fields should not crash the app.
- Invalid config should be logged and should fall back to default config.
- Config reload should be available from tray menu.
- Config schema should be versioned.

### Example config

```json
{
  "schema_version": 1,
  "trigger": {
    "type": "left_right_hold",
    "hold_ms": 180,
    "deadzone_px": 24
  },
  "overlay": {
    "items": 8,
    "radius_px": 96,
    "show_labels": true,
    "theme": "dark"
  },
  "actions": {
    "up": {
      "type": "open_url",
      "label": "ChatGPT",
      "value": "https://chat.openai.com"
    },
    "up_right": {
      "type": "open_url",
      "label": "Gmail",
      "value": "https://mail.google.com"
    },
    "right": {
      "type": "hotkey",
      "label": "Copy",
      "value": "ctrl+c"
    },
    "down_right": {
      "type": "hotkey",
      "label": "Paste",
      "value": "ctrl+v"
    },
    "down": {
      "type": "paste_text",
      "label": "Email",
      "value": "name@example.com"
    },
    "down_left": {
      "type": "open_folder",
      "label": "Downloads",
      "value": "%USERPROFILE%\\Downloads"
    },
    "left": {
      "type": "open_app",
      "label": "Terminal",
      "value": "wt.exe"
    },
    "up_left": {
      "type": "open_app",
      "label": "Explorer",
      "value": "explorer.exe"
    }
  },
  "disabled_apps": [
    "valorant.exe",
    "cs2.exe",
    "blender.exe"
  ]
}
```

### Config data model

Create Rust types similar to:

```rust
struct AppConfig {
    schema_version: u32,
    trigger: TriggerConfig,
    overlay: OverlayConfig,
    actions: HashMap<Direction, ActionConfig>,
    disabled_apps: Vec<String>,
}

struct TriggerConfig {
    trigger_type: TriggerType,
    hold_ms: u64,
    deadzone_px: f64,
}

struct OverlayConfig {
    items: MenuItemCount,
    radius_px: f64,
    show_labels: bool,
    theme: Theme,
}

enum Direction {
    Up,
    UpRight,
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
}

enum ActionConfig {
    OpenUrl { label: String, value: String },
    OpenApp { label: String, value: String },
    OpenFolder { label: String, value: String },
    Hotkey { label: String, value: String },
    PasteText { label: String, value: String },
}
```

Use serde tagging to map cleanly to JSON.

### Config validation rules

Validate:

- `schema_version == 1`
- `hold_ms` between 50 and 2000
- `deadzone_px` between 0 and 200
- `radius_px` between 40 and 300
- overlay items is 4 or 8
- action values are non-empty
- action labels are non-empty
- unknown direction keys should be rejected or ignored with warning

Validation errors should be logged.

Do not panic on invalid config.

---

## 7. Internal architecture

### Proposed source structure

Use the generated Tauri project structure, but keep Rust modules clean.

Suggested Rust structure:

```text
src-tauri/
  src/
    main.rs
    app.rs
    config/
      mod.rs
      model.rs
      loader.rs
      defaults.rs
      validate.rs
    input/
      mod.rs
      mouse_hook.rs
      mouse_event.rs
      trigger_state.rs
      direction.rs
    overlay/
      mod.rs
      overlay_controller.rs
      overlay_payload.rs
    actions/
      mod.rs
      action_runner.rs
      open_target.rs
      hotkey.rs
      paste_text.rs
    platform/
      mod.rs
      windows/
        mod.rs
        active_app.rs
        hooks.rs
        send_input.rs
        shell.rs
    tray/
      mod.rs
    logging/
      mod.rs
    error.rs
```

Suggested frontend structure:

```text
src/
  App.tsx
  overlay/
    RadialOverlay.tsx
    radialGeometry.ts
    types.ts
  styles.css
```

If using plain HTML/JS instead of React, keep the same conceptual separation.

### Dependency guidance

Keep dependencies minimal.

Likely useful Rust crates:

- `tauri`
- `serde`
- `serde_json`
- `thiserror`
- `tracing`
- `tracing-subscriber`
- `directories`
- `windows`
- `url`
- `arboard` only if clipboard via Win32 is too slow to implement

Avoid adding:

- large GUI frameworks beyond Tauri
- plugin systems
- scripting engines
- database dependencies
- async runtimes unless Tauri requires them
- global input crates if direct Win32 hook is already implemented

### Error handling

Use a small application error enum.

Example categories:

```text
ConfigError
HookError
OverlayError
ActionError
PlatformError
```

Do not use stringly typed errors everywhere.

Do not panic on recoverable app errors.

Allowed panics:

- development-only impossible states
- tests

User-facing runtime errors should be logged and should not crash the app.

---

## 8. Global mouse hook design

### Requirement

Implement a low-level mouse hook on Windows.

Use Win32 low-level mouse hook APIs through the `windows` crate.

### Required behaviors

The hook layer should:

- Receive mouse down/up/move events.
- Convert them into internal `MouseEvent`.
- Send events to the trigger state machine.
- Keep hook callback minimal.
- Avoid expensive work inside the hook callback.
- Never perform action execution inside the hook callback.
- Unhook cleanly on app exit.

### Internal mouse event model

Create a normalized event enum:

```rust
enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

enum MouseEventKind {
    ButtonDown(MouseButton),
    ButtonUp(MouseButton),
    Move,
    Wheel,
}

struct MouseEvent {
    kind: MouseEventKind,
    x: i32,
    y: i32,
    timestamp_ms: u64,
    injected: bool,
}
```

### Hook callback rule

The hook callback should do only this:

1. Parse event.
2. Push/send event to an internal channel.
3. Return quickly.

The state machine and action execution should run outside the hook callback.

### Event consumption

MVP behavior:

- In `Idle` and `PendingTrigger`, normally pass events through.
- Once overlay is visible, consume mouse events related to the trigger where necessary to avoid accidental context menus/clicks.
- Do not block unrelated events unless required.
- Always prefer not breaking normal app behavior.

Keep this part conservative. A small accidental click-through issue is less bad than breaking global input.

---

## 9. Trigger state machine

### States

Implement pure state machine that can be tested without Windows APIs.

States:

```text
Idle
PendingTrigger
OverlayVisible
Executing
Cancelled
```

Better Rust shape:

```rust
enum TriggerState {
    Idle,
    Pending {
        started_at_ms: u64,
        origin: Point,
        left_down: bool,
        right_down: bool,
    },
    OverlayVisible {
        origin: Point,
        selected: Option<Direction>,
        shown_at_ms: u64,
    },
}
```

`Executing` and `Cancelled` may be transient outputs rather than persistent states.

### Outputs

State machine should return commands, not directly mutate UI.

Example:

```rust
enum TriggerCommand {
    None,
    ShowOverlay { origin: Point },
    UpdateSelection { selected: Option<Direction> },
    HideOverlay,
    Execute { direction: Direction },
    Cancel,
}
```

The app controller handles these commands.

### Unit tests

Add tests for:

1. No overlay before hold threshold.
2. Overlay after left+right held for `hold_ms`.
3. Cancel when released inside deadzone.
4. Execute `Up` when dragged upward and released.
5. Execute `Right` when dragged right and released.
6. Direction mapping works for all 8 directions.
7. Disabled app prevents overlay.
8. Early release returns to idle.

---

## 10. Overlay implementation

### Window

Create a dedicated Tauri window named:

```text
overlay
```

Window settings:

```text
visible: false
decorations: false
transparent: true
always_on_top: true
skip_taskbar: true
resizable: false
shadow: false if supported
focus: false if supported
```

If focus prevention is not reliable in Tauri, accept MVP behavior but document it.

### Rust-to-frontend payload

Rust should emit overlay state to frontend.

Example payload:

```json
{
  "visible": true,
  "origin": { "x": 1200, "y": 600 },
  "radius_px": 96,
  "deadzone_px": 24,
  "items": [
    {
      "direction": "up",
      "label": "ChatGPT",
      "action_type": "open_url"
    }
  ],
  "selected": "up"
}
```

### Frontend rendering

Render using simple HTML/CSS/SVG.

Preferred MVP approach:

- Fullscreen transparent overlay window.
- Place radial menu at absolute position based on origin.
- Use CSS transform for item positioning.
- Use simple circles or wedge-like buttons.
- Highlight selected item.

Avoid:

- Canvas unless necessary.
- Complex animations.
- Heavy icon libraries.
- Drag/drop settings UI.

### Frontend acceptance

Overlay is acceptable when:

- It appears around the cursor.
- It updates highlight smoothly.
- It hides reliably.
- It does not visibly lag.
- It does not permanently steal focus after hiding.

---

## 11. Action execution

### General rule

Actions must run after overlay hides or at least while it is hiding.

Do not keep overlay visible while launching an action.

### Supported action types

#### 11.1 Open URL

Input:

```json
{
  "type": "open_url",
  "label": "ChatGPT",
  "value": "https://chat.openai.com"
}
```

Behavior:

- Validate URL.
- Open in default browser.
- Log error if it fails.

#### 11.2 Open app

Input:

```json
{
  "type": "open_app",
  "label": "Terminal",
  "value": "wt.exe"
}
```

Behavior:

- Use ShellExecute or equivalent.
- Support executable name or absolute path.
- Expand environment variables where practical.
- Log error if launch fails.

#### 11.3 Open folder

Input:

```json
{
  "type": "open_folder",
  "label": "Downloads",
  "value": "%USERPROFILE%\\Downloads"
}
```

Behavior:

- Expand environment variables.
- Open folder with Explorer/default file manager.
- Log error if path does not exist or launch fails.

#### 11.4 Paste text

Input:

```json
{
  "type": "paste_text",
  "label": "Email",
  "value": "name@example.com"
}
```

Behavior:

1. Save current clipboard contents if feasible.
2. Put configured text into clipboard.
3. Send Ctrl+V.
4. Optionally restore previous clipboard after short delay if feasible.

MVP acceptable simplification:

- Do not restore clipboard.
- But log/document that MVP paste action overwrites clipboard.

Preferred behavior:

- Restore clipboard after 500ms if implementation is stable.

#### 11.5 Send hotkey

Input:

```json
{
  "type": "hotkey",
  "label": "Copy",
  "value": "ctrl+c"
}
```

Behavior:

- Parse hotkey string.
- Support common modifiers:
  - ctrl
  - alt
  - shift
  - win
- Support normal keys:
  - letters A-Z
  - digits 0-9
  - enter
  - tab
  - escape
  - space
  - backspace
  - delete
  - arrows
  - function keys F1-F12
- Send key down events for modifiers.
- Send key press for main key.
- Release modifiers in reverse order.
- Always release keys even if an error occurs after partial press.

### Action safety

Do not implement dangerous destructive actions in MVP.

No delete file action.

No arbitrary command action in MVP unless explicitly asked later.

If `run_command` exists in config, reject it with a logged error for now.

---

## 12. Active app detection and disabled apps

### Requirement

Before showing overlay, check foreground app executable name.

If foreground app matches `disabled_apps`, do not show overlay.

### Matching rules

- Case-insensitive.
- Match executable name only by default.
- Example:
  - `blender.exe`
  - `valorant.exe`
  - `cs2.exe`

### Implementation direction

Use Windows API to:

1. Get foreground window.
2. Get process ID for that window.
3. Resolve executable path.
4. Extract filename.
5. Compare to disabled list.

### Important

Capture foreground app before showing overlay.

Once overlay is visible, the overlay itself may become the foreground window depending on implementation.

---

## 13. Tray behavior

### MVP tray menu

Tray menu items:

```text
Orbit
-----
Reload config
Open config folder
Quit
```

Optional:

```text
Enable / Disable Orbit
```

### Behavior

- Quit should unhook mouse hook and exit cleanly.
- Reload config should reload JSON and update overlay items.
- Open config folder should open `%APPDATA%/Orbit`.

---

## 14. Logging

### Log location

```text
%APPDATA%/Orbit/logs/orbit.log
```

### Log events

Log:

- App start.
- Config path.
- Config load success/failure.
- Hook installation success/failure.
- Overlay show/hide errors.
- Action execution success/failure.
- Disabled app suppression.
- App shutdown.

### Do not log

Do not log:

- All mouse movement.
- Every click.
- User clipboard content.
- Paste text content.
- Full URLs if not needed.
- Sensitive user data.

Privacy matters. Log only operational facts.

---

## 15. Privacy and security rules

Orbit should be local-first.

MVP must not include:

- Telemetry.
- Cloud sync.
- Remote config.
- Account login.
- Event analytics.
- Uploads.
- Network calls except opening user-configured URLs.

The app listens to mouse events only to detect the trigger. It must not persist raw mouse event history.

Clipboard operations should be limited to explicit paste actions.

If paste text action is used, do not log the pasted text.

---

## 16. Performance budget

### Idle

When idle:

```text
CPU: approximately 0%
Memory: reasonable for Tauri utility
No polling loops
No constant frontend rendering
No repeated config reads
```

### Trigger latency

After hold threshold is reached:

```text
Overlay should appear fast enough to feel immediate.
Target: under 50ms after trigger confirmation.
```

### Movement update

Selection highlight should track cursor smoothly.

Do not send excessive frontend events if they cause jank. Coalesce or throttle only if needed.

### Startup

App should start quickly and move to tray/background.

---

## 17. Implementation phases

## Phase 0 — Project setup

### Goal

Create a minimal Tauri app that builds and runs.

### Tasks

1. Create Tauri project.
2. Use Rust backend.
3. Use simple frontend.
4. Add tray support.
5. Add logging setup.
6. Add basic app constants:
   - app name
   - config path
   - log path

### Acceptance criteria

- `cargo tauri dev` or equivalent starts the app.
- Tray icon/menu appears.
- Quit works.
- Logs are written to local log file.

### Verification

Run:

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo tauri dev
```

Use actual project scripts if generated scripts differ.

---

## Phase 1 — Config system

### Goal

Load and validate user-editable JSON config.

### Tasks

1. Add config model.
2. Add default config.
3. Add config directory creation.
4. If config missing, write default config.
5. Load config on startup.
6. Validate config values.
7. Add tray menu command: Reload config.
8. Add tray menu command: Open config folder.

### Acceptance criteria

- Missing config creates default config.
- Valid config loads.
- Invalid config does not crash app.
- Reload config works.
- Unit tests cover default and invalid config behavior.

### Verification

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
```

---

## Phase 2 — Pure trigger state machine

### Goal

Implement trigger logic independent of Windows hook.

### Tasks

1. Add normalized `MouseEvent`.
2. Add `TriggerState`.
3. Add `TriggerCommand`.
4. Add direction calculation.
5. Add unit tests.

### Acceptance criteria

- All trigger behavior can be tested without Tauri and without Win32.
- Direction mapping works for 4-way and 8-way modes.
- No Windows-specific code exists in state machine module.

### Verification

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
```

---

## Phase 3 — Overlay window

### Goal

Create a hidden transparent overlay window and render radial menu state.

### Tasks

1. Configure dedicated overlay window.
2. Add frontend radial overlay component.
3. Add Rust overlay controller.
4. Add command/event to show overlay at coordinates.
5. Add command/event to update selected direction.
6. Add command/event to hide overlay.
7. Add temporary debug command or dev shortcut to test overlay without mouse hook.

### Acceptance criteria

- Overlay can be shown manually in dev.
- Overlay appears around configured coordinates.
- Selection highlight updates.
- Overlay hides reliably.
- Overlay does not show in taskbar.

### Verification

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo tauri dev
```

Manual test:

- Show overlay at center of screen.
- Update each direction.
- Hide overlay.

---

## Phase 4 — Windows mouse hook

### Goal

Install global low-level mouse hook and feed normalized events into the state machine.

### Tasks

1. Add Windows hook module behind platform abstraction.
2. Register low-level mouse hook on startup.
3. Keep callback minimal.
4. Send normalized events over channel.
5. Process events in app controller.
6. Unhook on app exit.
7. Log hook install/uninstall.

### Acceptance criteria

- App receives global mouse events.
- App detects left+right hold.
- No action is executed yet unless overlay integration is ready.
- Quit unhooks cleanly.
- App does not spike CPU while idle.

### Verification

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo tauri dev
```

Manual test:

- Start app.
- Hold left+right.
- Confirm logs show trigger detection.
- Quit and confirm no stuck hook behavior.

---

## Phase 5 — Connect hook, state machine, and overlay

### Goal

Make the complete interaction work without actions.

### Tasks

1. On trigger confirmed, show overlay.
2. On mouse movement, update selected direction.
3. On release inside deadzone, cancel and hide.
4. On release with selected direction, emit execute command but do not run real action yet.
5. Hide overlay after release.

### Acceptance criteria

- Holding trigger shows overlay.
- Moving cursor highlights directions.
- Releasing in center cancels.
- Releasing on direction logs selected action.
- Disabled app check prevents overlay.

### Verification

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo tauri dev
```

Manual test:

- Try each direction.
- Try early release.
- Try deadzone cancel.
- Try disabled app.

---

## Phase 6 — Action runner

### Goal

Execute MVP actions from config.

### Tasks

1. Implement action lookup by direction.
2. Implement open URL.
3. Implement open app.
4. Implement open folder.
5. Implement hotkey parser.
6. Implement SendInput-based hotkey execution.
7. Implement paste text.
8. Log action result.

### Acceptance criteria

- Each configured direction runs the expected action.
- Missing action cancels safely.
- Failed action logs error and app continues.
- Hotkey action releases all pressed keys.
- Paste action never logs pasted content.

### Verification

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo tauri dev
```

Manual test:

- Open URL.
- Open folder.
- Open app.
- Send Ctrl+C in text editor.
- Paste text in text editor.
- Trigger an invalid action and confirm app does not crash.

---

## Phase 7 — Stabilization

### Goal

Make MVP reliable enough for one-day personal use.

### Tasks

1. Test with common apps:
   - Chrome
   - VS Code
   - Notepad
   - File Explorer
   - Terminal
2. Test disabled apps.
3. Test app restart.
4. Test invalid config.
5. Test rapid trigger/cancel.
6. Fix stuck overlay.
7. Fix stuck modifier keys if any.
8. Add README.

### Acceptance criteria

- App can run for several hours.
- Overlay never gets stuck visible.
- App can quit cleanly.
- Invalid config does not crash app.
- No continuous high CPU usage.
- No severe input breakage.

### Verification

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo tauri build
```

---

## Phase 8 — Optional polish after MVP

Only do this after Phases 0-7 are done.

Potential improvements:

1. Settings window.
2. Enable/disable toggle from tray.
3. Start on boot.
4. App-specific profiles.
5. Custom icons.
6. Theme options.
7. Better animation.
8. Clipboard restore after paste.
9. More trigger types:
   - middle mouse hold
   - side button hold
   - alt + right click
10. Export/import config.

Do not start Phase 8 before the MVP interaction feels excellent.

---

## 18. Testing strategy

### Unit tests

Required unit tests:

- Config parsing.
- Config validation.
- Direction mapping.
- Trigger state machine.
- Hotkey parser.
- Disabled app matching.

### Integration tests

Use sparingly.

Do not try to fully automate global mouse hook behavior in MVP.

### Manual test checklist

Before considering MVP done:

```text
[ ] App starts.
[ ] Tray icon appears.
[ ] Config file is created.
[ ] Reload config works.
[ ] Left+right hold shows overlay.
[ ] Early release does nothing.
[ ] Deadzone release cancels.
[ ] Each direction highlights correctly.
[ ] Each action type works.
[ ] Disabled apps prevent overlay.
[ ] Quit cleans up.
[ ] App can be restarted.
[ ] CPU is near-zero while idle.
[ ] No raw mouse activity is logged.
[ ] Paste text content is not logged.
```

---

## 19. Coding agent instructions

### General

Act like a senior engineer.

Before coding each phase:

1. Inspect current repo structure.
2. Identify existing scripts.
3. Use existing conventions.
4. Make the smallest durable change.
5. Run verification commands.

### Scope control

Do not add features outside the current phase.

Do not implement settings UI before the config-file MVP works.

Do not add plugin architecture.

Do not add cloud features.

Do not add analytics.

Do not add AI features.

### Code quality

- Keep unsafe Win32 code isolated.
- Keep pure logic testable.
- Keep Tauri-specific code out of state machine.
- Avoid long functions.
- Avoid global mutable state unless unavoidable for hook callback.
- Prefer channels/events over doing work inside callbacks.
- Log operational errors.
- Do not panic on user config errors.

### Commit/checkpoint style

After each phase, report:

```text
What changed:
- ...

Verified:
- command: result

Known limitations:
- ...
```

### If blocked

If a Tauri setting or Windows API behavior is not working:

1. Document the exact issue.
2. Keep the smallest working fallback.
3. Do not rewrite the entire architecture.
4. Do not pull in a large dependency unless clearly justified.

---

## 20. Initial files to create or modify

Expected starting files after Tauri scaffolding:

```text
README.md
plan.md
package.json
src/
src-tauri/
```

Likely files to create:

```text
src-tauri/src/config/model.rs
src-tauri/src/config/loader.rs
src-tauri/src/config/defaults.rs
src-tauri/src/config/validate.rs

src-tauri/src/input/mouse_event.rs
src-tauri/src/input/trigger_state.rs
src-tauri/src/input/direction.rs

src-tauri/src/platform/windows/hooks.rs
src-tauri/src/platform/windows/active_app.rs
src-tauri/src/platform/windows/send_input.rs
src-tauri/src/platform/windows/shell.rs

src-tauri/src/actions/action_runner.rs
src-tauri/src/actions/hotkey.rs
src-tauri/src/actions/paste_text.rs
src-tauri/src/actions/open_target.rs

src-tauri/src/overlay/overlay_controller.rs
src-tauri/src/overlay/overlay_payload.rs

src-tauri/src/tray/mod.rs
src-tauri/src/logging/mod.rs
src-tauri/src/error.rs

src/overlay/RadialOverlay.tsx
src/overlay/radialGeometry.ts
src/overlay/types.ts
src/styles.css
```

Adjust filenames if the selected frontend template differs.

---

## 21. README requirements

Create a README with:

1. What Orbit is.
2. MVP limitations.
3. How to run in dev.
4. How to build.
5. Where config file lives.
6. Example config.
7. Privacy note.
8. Troubleshooting:
   - overlay does not appear
   - hotkeys do not work
   - app conflicts with games
   - invalid config
9. Known limitations:
   - Windows only
   - left+right trigger can conflict with apps
   - no settings UI yet
   - paste may overwrite clipboard if restore is not implemented

---

## 22. Definition of Done for MVP

MVP is done when all of these are true:

```text
[ ] App builds on Windows.
[ ] App runs as tray/background utility.
[ ] Config file is created and loaded.
[ ] Global mouse trigger works.
[ ] Radial overlay appears near cursor.
[ ] Direction selection works.
[ ] Cancel works.
[ ] Disabled apps work.
[ ] Open URL works.
[ ] Open app/path works.
[ ] Open folder works.
[ ] Hotkey action works.
[ ] Paste text action works.
[ ] App logs operational errors.
[ ] App does not log sensitive content.
[ ] Unit tests pass.
[ ] Clippy passes.
[ ] App can run for one day without being annoying.
```

---

## 23. MVP product copy

Use this copy in README or app description:

```text
Orbit is a lightweight mouse command wheel for Windows. Hold your mouse trigger, flick toward a direction, and release to run your favorite actions from anywhere. Open apps, launch URLs, paste snippets, and send hotkeys without breaking your flow.
```

Thai version:

```text
Orbit คือเมนูคำสั่งส่วนตัวสำหรับ Windows ที่เรียกได้ด้วยเมาส์จากทุกแอป กด trigger ค้าง ลากไปยังทิศที่ตั้งไว้ แล้วปล่อยเพื่อเปิดแอป เปิดเว็บ วางข้อความ หรือส่งคีย์ลัดทันที
```

---

## 24. Final implementation warning

The success of this app is not the number of features.

The success of this app is whether the trigger and overlay feel fast, predictable, and non-annoying after a full day of use.

When in doubt, remove scope and improve the core interaction.
