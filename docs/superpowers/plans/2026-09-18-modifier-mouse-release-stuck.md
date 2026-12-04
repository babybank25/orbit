# Modifier-Mouse Release Hang Fix Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the modifier-mouse radial trigger cancel or execute immediately when either part of the trigger is released, including the case where the modifier is released before the mouse button.

**Architecture:** Keep the existing `TriggerStateMachine` and overlay timeout unchanged. Make the low-level hook distinguish “can start” (modifier plus configured mouse button) from “must end” (configured mouse button release or configured modifier key release), expose the decision as a pure helper, and use the same helper-driven behavior in the Windows hook paths.

**Tech Stack:** Rust 2021, Tauri 2, Windows low-level mouse/keyboard hooks, `cargo test`, MSVC Developer environment.

**Spec:** `docs/superpowers/specs/2026-06-23-orbit-mvp-phase-0-7-design.md` — trigger ownership and release behavior, especially lines 50-54 and 76-84.

## Global Constraints

- Preserve the existing start gesture: activation starts only when the configured modifier and configured mouse button are both down.
- A configured mouse-button release must end an active modifier-mouse activation even when the modifier is already up.
- A configured modifier key release must also end an active modifier-mouse activation, including left/right Windows virtual-key variants.
- Release events must continue through to Windows; do not reintroduce stuck OS mouse or keyboard buttons.
- Keep the 5-second overlay timeout as a safety net, not the normal release path.
- Do not add dependencies or change the trigger state machine, overlay payload, tray menu, or action configuration schema.
- Run Rust commands inside the repository’s VS 2022 Developer environment; release verification must use `npm run build:release` (`tauri build --no-bundle`).
- Do not commit changes unless the user explicitly requests a commit.

---

### Task 1: Add failing pure decision tests for modifier-mouse release order

**Files:**
- Modify: `src-tauri/src/hook.rs:419-447` (decision enum/helper area)
- Test: `src-tauri/src/hook.rs:702-836` (existing hook unit-test module)

**Interfaces:**
- Produce a pure helper with this exact contract for the production hook and tests:

```rust
fn decide_modifier_mouse_event(
    is_down: bool,
    modifier_matches: bool,
    button_matches: bool,
    activation_active: bool,
    overlay_active: bool,
) -> MouseEventDecision
```

- `StartActivation` is returned only for a button-down where `modifier_matches && button_matches && !activation_active`.
- `EndActivation` is returned for a configured button-up (`!is_down && button_matches && activation_active`) even when `modifier_matches == false`.
- An active/visible capture blocks unrelated button-down events; otherwise the helper returns `PassThrough`.

- [x] **Step 1: Make the decision enum available to production code and add the failing release-order tests**

Remove the test-only gate from `MouseEventDecision` so the hook can use the same pure result type. Add tests with explicit inputs:

```rust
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
```

Keep the existing generic mouse-release tests unchanged so the current mouse-combo contract remains covered.

- [x] **Step 2: Add a failing pure test for modifier-key release**

Add a small helper for configured modifier virtual keys and test all three configured modifiers. The helper contract is:

```rust
fn is_configured_modifier_key(config: ActivationModifierKey, vk: u32) -> bool
```

The test must assert that `VK_MENU`, `VK_CONTROL`, and `VK_SHIFT` match their configured modifier, and that an unrelated key does not match. Include left/right variants (`VK_LMENU`/`VK_RMENU`, `VK_LCONTROL`/`VK_RCONTROL`, `VK_LSHIFT`/`VK_RSHIFT`) in the expected matching sets.

- [x] **Step 3: Run only the new hook tests and confirm they fail before implementation**

Run from `D:\Orbit` in a VS 2022 Developer shell:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml hook::tests::modifier_mouse
```

Expected: the new tests fail because the decision/helper behavior does not yet exist. Do not weaken the assertions to make the existing implementation pass.

---

### Task 2: Implement release-order-safe modifier-mouse hook handling

**Files:**
- Modify: `src-tauri/src/hook.rs:395-413` (modifier/button matching helpers)
- Modify: `src-tauri/src/hook.rs:419-480` (pure decision helpers)
- Modify: `src-tauri/src/hook.rs:640-691` (keyboard hook dispatch)
- Modify: `src-tauri/src/hook.rs:607-623` (modifier-mouse mouse dispatch)

**Interfaces:**
- Add a helper that maps `ActivationModifierMouse.mouse_button` to the existing `MouseButton` enum, so start and release paths use one configured-button mapping.
- Add `is_configured_modifier_key(ActivationModifierKey, u32) -> bool` and use it for left/right modifier key variants.
- Use `decide_modifier_mouse_event(...) -> MouseEventDecision` in the mouse hook; do not duplicate the start/end condition in tests and production.

- [x] **Step 1: Factor configured-button and modifier-key matching**

Extract the existing `match config.mouse_button` mapping from `matches_modifier_button` into a reusable configured-button helper. Keep `matches_modifier_button` strict for start detection: it must require both the configured button and the current modifier mask. Implement `is_configured_modifier_key` with explicit comparisons for each configured modifier:

```rust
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
```

The `.0 as u32` conversions are required because the Windows crate exposes these constants as virtual-key newtypes while the hook event supplies a `u32`; the required behavior is matching any generic, left, or right VK code for the configured modifier.

- [x] **Step 2: Implement the pure mouse decision helper**

Implement `decide_modifier_mouse_event` so start and end semantics are separated:

```rust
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
```

This preserves the existing start requirement while allowing a button-up to finish after the modifier has been released.

- [x] **Step 3: Wire the mouse hook to the helper**

In the `ActivationTriggerType::ModifierMouse` branch, compute:

```rust
let modifier_matches = matches_modifier_button(
    runtime_config.modifier_mouse,
    current_modifiers_mask(),
    button,
);
let button_matches = configured_modifier_mouse_button(runtime_config.modifier_mouse) == button;
```

Dispatch the pure decision. On `StartActivation`, call `emit_activation_start_from_point(ms.pt)` and return `LRESULT(1)`. On `EndActivation`, call `emit_activation_end()` and allow the mouse-up to pass through. Preserve pass-through/block behavior for unrelated events and leave the existing mouse-combo branches unchanged.

- [x] **Step 4: End modifier-mouse activation on modifier key-up**

In `keyboard_proc`, add a `ModifierMouse` branch before the existing early return for non-`KeyboardShortcut` trigger types. When `is_key_up && ACTIVATION_ACTIVE && is_configured_modifier_key(runtime_config.modifier_mouse.modifier, vk)`, call `emit_activation_end()` and return `CallNextHookEx(...)` so Windows receives the key-up. For other modifier-mouse keyboard events, pass through unchanged. Keep the current `KeyboardShortcut` decision path exactly as-is.

- [x] **Step 5: Run the focused tests and confirm they pass**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml hook::tests::modifier_mouse
cargo test --manifest-path src-tauri/Cargo.toml hook
```

Expected: all new release-order tests and all existing hook tests pass, with no change to the existing mouse-combo or keyboard-shortcut assertions.

---

### Task 3: Verify the complete trigger behavior and release artifact

**Files:**
- Modify: none unless a verification failure identifies a regression in `src-tauri/src/hook.rs`
- Inspect: `C:/Users/<user>/AppData/Roaming/Orbit/logs/orbit-runtime-trace.log`

**Interfaces:**
- The low-level hook must emit one `hook.activation.end` for either release order.
- The trigger loop must then emit `trigger_loop.cancel` when no direction is selected, or `trigger_loop.execute <Direction>` when one is selected.
- The timeout path remains available only if neither release event arrives.

- [x] **Step 1: Run the full Rust suite under MSVC**

Run:

```powershell
cmd.exe /d /c 'call "C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\Tools\VsDevCmd.bat" -arch=x64 >nul && cargo test --manifest-path src-tauri/Cargo.toml'
```

Expected: the full suite passes (current baseline is 84 tests; the new regression tests increase the count).

- [x] **Step 2: Run the existing frontend/source contract checks**

Run the scripts that do not require changing behavior:

```powershell
npm run test:hygiene
npm run test:workflow
npm run test:overlay-event
npm run test:overlay-hit
npm run test:action-validation
npm run test:shortcut-validation
npm run test:shortcut-utils
```

Expected: all existing checks pass; no frontend files or contracts should change for this Rust-only fix.

- [x] **Step 3: Build the release executable using the repository policy**

Run:

```powershell
cmd.exe /d /c 'call "C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\Tools\VsDevCmd.bat" -arch=x64 >nul && npm run build:release'
```

Expected: `src-tauri/target/release/Orbit.exe` is produced by the no-bundle build. Stop and diagnose any compiler/linker error before continuing.

- [ ] **Step 4: Perform the manual release-order matrix on Windows**

With the configured `Alt + Right Click` trigger:

1. Hold `Alt`, press/hold Right Click until the overlay appears, move into no direction, release Right Click while still holding `Alt`; verify immediate cancel and hidden overlay.
2. Hold `Alt`, press/hold Right Click until the overlay appears, release `Alt` first while holding Right Click; verify immediate cancel and hidden overlay.
3. Repeat both sequences immediately; verify the next activation opens normally and is not blocked by stale `ACTIVATION_ACTIVE` state.
4. Select a direction and release in both release orders; verify the selected action executes once.
5. Confirm ordinary mouse/keyboard input is not left held after each sequence.

Execution note: not run in this session because native desktop input automation is unavailable in the current environment; keep this as a manual follow-up check.

Inspect the runtime trace after each sequence. Expected ordering is `hook.activation.end` followed by `trigger_loop.cancel`/`trigger_loop.execute`; no normal release case should wait for the 5-second timeout.

- [x] **Step 5: Review the final diff and status**

Run:

```powershell
git diff -- src-tauri/src/hook.rs docs/superpowers/plans/2026-09-18-modifier-mouse-release-stuck.md
git diff --check
git status --short
```

Confirm only the intended hook source and plan file are changed; preserve unrelated pre-existing `.serena/` and generated workspace state unless the user separately authorizes cleanup.

---

## Self-Review Checklist

- The plan covers the observed missing `hook.activation.end` and the 4,999 ms timeout symptom.
- Start behavior still requires modifier plus configured button.
- Both release orders are covered by pure tests and manual verification.
- Existing mouse-combo and keyboard-shortcut paths are explicitly preserved.
- No schema, dependency, tray, overlay, or timeout redesign is included.
- The plan does not authorize a commit or destructive cleanup.
