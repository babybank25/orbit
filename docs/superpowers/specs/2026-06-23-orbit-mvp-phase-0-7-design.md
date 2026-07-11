# Orbit MVP Phase 0-7 Design

## Summary

This document defines the approved design for bringing Orbit to a usable, correct, and maintainable MVP according to `plan.md` Phases 0-7.

The work is function-first. Orbit keeps its current product scope and core interaction model. The goal is not to invent a broader product, but to make the existing Orbit MVP work reliably in real daily use on Windows.

## Approved Scope

- Complete Phases 0-7 from `plan.md`.
- Keep the product intent and interaction model defined in `plan.md`.
- Prioritize correctness, safety, and maintainability over visual expansion.
- Refactor internal structure as needed to remove dead code, reduce spaghetti logic, and make behavior testable.

## Explicit Non-Goals

- Do not expand Orbit into a larger multi-page product beyond the MVP described in `plan.md`.
- Do not implement optional Phase 8 work in this round.
- Do not redesign the product flow away from the current radial-trigger model.
- Do not add speculative features not required by `plan.md`.

## Success Criteria

Orbit is accepted for this round only if all of the following are true:

- Trigger activation works reliably in repeated real use.
- Overlay never gets stuck visible.
- Pointer and click input do not leak into background apps while the trigger is active or the overlay is visible.
- Config save and reload change runtime behavior immediately where the plan requires runtime updates.
- Disabled apps suppression works against the real foreground app.
- All planned action types work in real use:
  - open URL
  - open app
  - open folder
  - paste text
  - send hotkey
- Tray behavior works in real use:
  - show app
  - reload config
  - open config folder
  - quit cleanly
- Invalid config never crashes the app.
- Release build succeeds and the built executable launches correctly.

## Product Behavior Boundaries

### Trigger and overlay

- Orbit remains a left+right hold radial launcher.
- The overlay is only shown after the configured hold threshold is met.
- Once the trigger sequence has started, Orbit owns the pointer interaction until it resolves to execute or cancel.
- While Orbit owns the interaction, input must not accidentally click or drag background apps.
- Releasing the trigger executes the selected action if a direction is selected, otherwise cancels.

### Disabled apps

- Orbit must capture the foreground app before showing the overlay.
- Matching is case-insensitive.
- Matching is by executable filename, not full path.
- If the foreground app is disabled, Orbit suppresses the overlay and logs the suppression.

### Config behavior

- Config on disk is the source of truth for persisted settings.
- In-memory config is the source of truth for runtime behavior between reloads.
- Saving config must validate before persisting or updating in-memory state.
- Reloading config from tray must update runtime behavior without restarting the app.

## Architecture Direction

The implementation will use targeted refactoring instead of a broad rewrite.

### 1. Input core

Refactor the mouse hook and trigger interaction into clearer, testable responsibilities:

- raw hook event capture
- hook suppression policy
- chord ownership and release behavior
- trigger state machine transitions
- overlay active state transitions

The hook path must keep hot-path behavior simple, explicit, and testable. Logic that can be pure should be moved into pure helpers with unit tests.

### 2. Runtime orchestration

The trigger loop must stop caching stale configuration. Runtime behavior must read current validated state when deciding:

- hold threshold
- deadzone
- overlay item count
- disabled app rules
- action mapping

The loop should coordinate state changes and UI actions, but not own unnecessary business logic.

### 3. Config service

Config responsibilities should remain grouped and explicit:

- load or create default config
- validate config
- save validated config
- reload config into runtime state

Failures should return clear errors or fall back only where the plan explicitly allows safe fallback.

### 4. Foreground app detection

Add a dedicated Windows-facing module or service for:

- reading the foreground window
- resolving process id
- resolving executable path
- extracting executable name
- matching against disabled apps

This logic must be isolated from hook logic so it can be reasoned about and tested separately where possible.

### 5. Action execution

Action execution should be centralized and consistent:

- each action type has one clear execution path
- success and failure are logged
- unsafe or malformed values are rejected cleanly
- background side effects are minimal and predictable

### 6. UI integration

The current settings page and overlay stay within MVP scope, but they must reflect real runtime state:

- settings save uses real validation
- disabled apps list edits affect real behavior after save or reload
- overlay rendering reflects current config
- tray controls affect the running app correctly

## Code Quality Rules For This Refactor

- Remove dead code when confirmed unused.
- Prefer smaller modules with clear ownership over one large flow file.
- Avoid hidden state and duplicated logic.
- Avoid fallback chains that mask real failures.
- Replace panic-prone runtime paths where reasonable with explicit error handling.
- Keep platform-specific code contained.
- Keep frontend pages valid HTML documents with clean structure.

## Testing Strategy

This round requires behavior-first verification, not only manual clicking.

### Unit tests

Add or extend tests for:

- trigger state machine transitions
- mouse suppression policy
- config validation edge cases
- disabled app filename matching helpers

### Integration-level verification

Verify through real commands:

- `cargo fmt`
- `cargo clippy -- -D warnings`
- `cargo test`
- `npm run build`
- `cargo build --release` or `npm run tauri build` depending on the affected stage

### Manual verification checklist

Manual checks must cover at least:

- repeated trigger open/cancel
- repeated trigger execute
- use over browser, editor, terminal, explorer
- disabled app suppression
- tray reload after config edit
- invalid config handling
- clean quit and restart

## Delivery Strategy

Implementation should proceed in vertical slices that preserve a runnable app:

1. Stabilize hook ownership and trigger correctness.
2. Fix runtime config refresh and tray/config integration.
3. Implement foreground app detection and disabled apps suppression.
4. Harden action execution behavior.
5. Clean up code structure and dead code.
6. Run full verification and produce a release build.

## Risks

- Mouse hook regressions can break primary usability, so hook changes must be test-backed.
- Foreground app detection can be affected by overlay focus timing, so detection must happen before overlay show.
- Runtime config updates can drift if state is cloned too early or cached in the wrong layer.
- Action automation can cause unintended side effects if synthetic input is not carefully scoped.

## Out Of Scope Until After This Round

- multi-profile product expansion
- analytics
- dashboard expansion
- optional polish beyond MVP reliability
- broad visual redesign unrelated to Phase 0-7 correctness

## Approval Record

Approved by the user on 2026-06-23 with the following decisions:

- Complete Phases 0-7.
- Function first.
- Acceptance is strict and release-oriented.
- Internal refactor is allowed wherever needed to make Orbit correct and maintainable.
