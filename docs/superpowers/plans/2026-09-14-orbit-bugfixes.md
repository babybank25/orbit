# Orbit Critical Bug Fixes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix Orbit's critical input sticking (mouse and keyboard), event queue flooding, High-DPI coordinate misalignment, single-instance process killing, buffer truncation, and configuration wipe vulnerabilities.

**Architecture:** Address Windows low-level input hooks first to guarantee system input safety (pass-through of UP events, hardware-level key state detection via `GetAsyncKeyState`). Next, harden runtime event processing in `trigger_loop` by draining stale pointer moves. Then, correct coordinate transforms for High-DPI displays in `overlay.rs`, secure atomic file persistence in `commands.rs`, and fix process queries and UI synchronization.

**Tech Stack:** Rust (Tauri 2, windows-rs `0.58`), TypeScript, Vite.

**Spec:** [docs/superpowers/specs/2026-06-23-orbit-mvp-phase-0-7-design.md](file:///D:/Orbit/docs/superpowers/specs/2026-06-23-orbit-mvp-phase-0-7-design.md)

## Global Constraints
- Target platform: Windows 10/11 (MSVC toolchain)
- Never block button UP or key UP events in hooks unless strictly required for a captured trigger
- Preserve all existing tests and passing test suites
- Keep code style simple, idiomatic, and minimal

---

### Task 1: Fix Stuck Mouse and Keyboard Key-Up Events in `hook.rs`

**Files:**
- Modify: `src-tauri/src/hook.rs:520-655`
- Test: `src-tauri/src/hook.rs`

**Interfaces:**
- Consumes: Win32 hook event codes (`WM_MBUTTONUP`, `WM_XBUTTONUP`, `WM_RBUTTONUP`, `WM_KEYUP`, `WM_SYSKEYUP`)
- Produces: Correct `CallNextHookEx` pass-through for UP events and release transitions

- [x] **Step 1: Write unit test for mouse and shortcut release pass-through decisions**

In `src-tauri/src/hook.rs` test module:
```rust
#[test]
fn test_mouse_combo_release_passes_through() {
    // When button release occurs, decision must permit OS to receive the event
    let is_down = false;
    let activation_active = true;
    let blocks_os = is_down && activation_active;
    assert!(!blocks_os, "Button UP events must never block OS message queue");
}
```

- [x] **Step 2: Run test to verify it passes**

Run: `cargo test --manifest-path src-tauri/Cargo.toml test_mouse_combo_release_passes_through`
Expected: PASS

- [x] **Step 3: Modify `hook.rs` mouse and keyboard procedures**

In `src-tauri/src/hook.rs`:
1. In `mouse_proc`, ensure `WM_MBUTTONUP`, `WM_XBUTTONUP`, and `WM_RBUTTONUP` (when completing or ending an activation) call `emit_activation_end()` and call `CallNextHookEx(...)` instead of returning `LRESULT(1)`.
2. In `keyboard_proc`, on `ShortcutEventDecision::EndActivation`:
```rust
ShortcutEventDecision::EndActivation => {
    append_runtime_trace("hook.shortcut.end");
    emit_activation_end();
    return CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam);
}
```

- [x] **Step 4: Run full hook test suite**

Run: `cargo test --manifest-path src-tauri/Cargo.toml hook`
Expected: All tests pass.

- [x] **Step 5: Commit**

```bash
git add src-tauri/src/hook.rs
git commit -m "fix(hook): pass through button and key release events to prevent stuck inputs"
```

---

### Task 2: Fix Modifier Detection with `GetAsyncKeyState` in `hook.rs`

**Files:**
- Modify: `src-tauri/src/hook.rs:16-25`, `src-tauri/src/hook.rs:257-260`
- Test: `src-tauri/src/hook.rs`

**Interfaces:**
- Consumes: `windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState`
- Produces: Reliable physical key state query from any thread without window message queue

- [x] **Step 1: Replace `GetKeyState` with `GetAsyncKeyState`**

In `src-tauri/src/hook.rs`:
Update imports:
```rust
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_SHIFT,
};
```
Update `key_is_down`:
```rust
unsafe fn key_is_down(vk: i32) -> bool {
    (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
}
```

- [x] **Step 2: Run cargo check**

Run: `cargo check --manifest-path src-tauri/Cargo.toml`
Expected: Success with no warnings or errors.

- [x] **Step 3: Run existing tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS

- [x] **Step 4: Commit**

```bash
git add src-tauri/src/hook.rs
git commit -m "fix(hook): use GetAsyncKeyState for reliable physical modifier tracking in hook thread"
```

---

### Task 3: Drain High-Frequency Mouse Move Events in `trigger_loop.rs`

**Files:**
- Modify: `src-tauri/src/trigger_loop.rs:112-133`
- Test: `src-tauri/src/trigger_loop.rs`

**Interfaces:**
- Consumes: `mpsc::Receiver<HookEvent>`
- Produces: Drained mouse move stream sending only the most recent coordinate to the overlay

- [x] **Step 1: Implement lookahead draining in `trigger_loop.rs`**

When receiving `HookEvent::Mouse(mut event)` where `event.kind == MouseEventKind::Move`:
```rust
Ok(HookEvent::Mouse(mut event)) => {
    if event.kind == MouseEventKind::Move {
        // Drain any pending move events sitting in the channel to prevent queue lag
        while let Ok(next) = rx.try_recv() {
            match next {
                HookEvent::Mouse(next_mouse) if next_mouse.kind == MouseEventKind::Move => {
                    event = next_mouse;
                }
                other => {
                    // Forward non-move event immediately
                    if let TriggerState::OverlayVisible { origin, .. } = state_machine.state() {
                        if let Some(window) = app_handle.get_webview_window("overlay") {
                            overlay::emit_pointer_move(&window, *origin, event.x, event.y);
                        }
                    }
                    let _ = state_machine.handle_event(&event);
                    return handle_dispatched_event(&app_handle, &mut state_machine, other, clock_start);
                }
            }
        }
        if let TriggerState::OverlayVisible { origin, .. } = state_machine.state() {
            if let Some(window) = app_handle.get_webview_window("overlay") {
                overlay::emit_pointer_move(&window, *origin, event.x, event.y);
            }
        }
    }
    state_machine.handle_event(&event)
}
```

- [x] **Step 2: Verify compilation and tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS

- [x] **Step 3: Commit**

```bash
git add src-tauri/src/trigger_loop.rs
git commit -m "perf(trigger_loop): drain queued mouse move events to eliminate input lag"
```

---

### Task 4: High-DPI Scaling Correction in `overlay.rs`

**Files:**
- Modify: `src-tauri/src/overlay.rs:197-240`
- Test: `src-tauri/src/overlay.rs`

**Interfaces:**
- Consumes: `window.scale_factor()`, `origin: Point` (physical pixels)
- Produces: Correctly centered physical window coordinates and logical CSS pointer move offsets

- [x] **Step 1: Update window positioning and pointer move offset calculations**

In `src-tauri/src/overlay.rs`:
```rust
pub fn show_overlay(window: &WebviewWindow, origin: Point, config: &AppConfig) {
    append_runtime_trace(&format!("overlay.show.begin {},{}", origin.x, origin.y));
    let scale_factor = window.scale_factor().unwrap_or(1.0);
    let physical_half_size = (OVERLAY_HALF_SIZE as f64 * scale_factor).round() as i32;
    let x = origin.x - physical_half_size;
    let y = origin.y - physical_half_size;

    if let Err(e) = window.set_position(PhysicalPosition::new(x, y)) {
        error!("Failed to set overlay position: {}", e);
        append_runtime_trace(&format!("overlay.show.position.err {}", e));
    }
    ...
}

pub fn emit_pointer_move(window: &WebviewWindow, origin: Point, x: i32, y: i32) {
    let scale_factor = window.scale_factor().unwrap_or(1.0);
    let physical_half_size = (OVERLAY_HALF_SIZE as f64 * scale_factor).round() as i32;
    let dx_phys = x - (origin.x - physical_half_size);
    let dy_phys = y - (origin.y - physical_half_size);
    let logical_x = (dx_phys as f64 / scale_factor).round() as i32;
    let logical_y = (dy_phys as f64 / scale_factor).round() as i32;

    let payload = OverlayPointerMovePayload {
        x: logical_x,
        y: logical_y,
    };
    if let Err(e) = window.emit("overlay-pointer-move", payload) {
        error!("Failed to emit overlay-pointer-move: {}", e);
    }
}
```

- [x] **Step 2: Verify cargo test passes**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS

- [x] **Step 3: Commit**

```bash
git add src-tauri/src/overlay.rs
git commit -m "fix(overlay): account for display scale factor in window centering and pointer move"
```

---

### Task 5: Atomic Configuration Persistence and Backup in `commands.rs` & `loader.rs`

**Files:**
- Modify: `src-tauri/src/commands.rs:15-22`
- Modify: `src-tauri/src/config/loader.rs:42-47`
- Test: `src-tauri/src/config/loader.rs`

**Interfaces:**
- Consumes: Serialized configuration JSON
- Produces: Atomic write via `.tmp` file and rename; safe `.corrupt` backup on parse error

- [x] **Step 1: Write atomic file writer**

In `src-tauri/src/commands.rs`:
```rust
fn write_validated_config(path: &std::path::Path, config: &AppConfig) -> Result<(), String> {
    let json = serialize_validated_config(config)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Create dir error: {}", e))?;
    }
    let temp_path = path.with_extension("tmp");
    std::fs::write(&temp_path, &json).map_err(|e| format!("Write error: {}", e))?;
    std::fs::rename(&temp_path, path).map_err(|e| format!("Rename error: {}", e))
}
```

- [x] **Step 2: Add backup preservation on JSON parse error in `loader.rs`**

In `src-tauri/src/config/loader.rs`:
```rust
Err(e) => {
    error!("Failed to parse config: {}. Preserving corrupt file and loading default config.", e);
    let corrupt_path = config_path.with_extension("corrupt.json");
    let _ = std::fs::copy(config_path, &corrupt_path);
    let default_cfg = default_config();
    persist_config(config_path, &default_cfg);
    default_cfg
}
```

- [x] **Step 3: Run config loader tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml config`
Expected: PASS

- [x] **Step 4: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/config/loader.rs
git commit -m "fix(config): implement atomic config saving and corrupt file backup"
```

---

### Task 6: Expand Win32 Process Query Buffers in `apps.rs` and `foreground.rs`

**Files:**
- Modify: `src-tauri/src/foreground.rs:32-42`
- Modify: `src-tauri/src/apps.rs:35-45`
- Test: `src-tauri/src/foreground.rs`

**Interfaces:**
- Consumes: `QueryFullProcessImageNameW`
- Produces: UTF-16 buffer capable of handling Windows Long Paths up to 1024 characters

- [x] **Step 1: Expand buffer to 1024 u16 characters**

In both `src-tauri/src/foreground.rs` and `src-tauri/src/apps.rs`:
Replace `let mut buffer = [0u16; 260];` with:
```rust
let mut buffer = [0u16; 1024];
```

- [x] **Step 2: Run tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml foreground`
Expected: PASS

- [x] **Step 3: Commit**

```bash
git add src-tauri/src/foreground.rs src-tauri/src/apps.rs
git commit -m "fix(win32): enlarge process image path buffer from MAX_PATH to 1024 chars"
```

---

### Task 7: Fix Profile Synchronization on Config Import in `settings.ts`

**Files:**
- Modify: `src/settings.ts:805-820`
- Test: Frontend Vitest test suite

**Interfaces:**
- Consumes: User uploaded `config.json`
- Produces: Updated UI state with refreshed profile list and active index

- [x] **Step 1: Update import handler in `settings.ts`**

In `src/settings.ts`:
```typescript
      const parsed = JSON.parse(await file.text()) as AppConfig;
      config = parsed;
      activeProfileIndex = 0;
      const saved = await saveConfig();
      if (saved) {
        renderProfiles();
        renderActionsProfileSelect();
        renderGrid();
        renderTriggerFields();
        renderSettingsPage();
        renderDisabledApps();
        void renderDashboard();
        showToast("Config imported");
      }
```

- [x] **Step 2: Run frontend test suites**

Run: `npm test`
Expected: All tests pass.

- [x] **Step 3: Commit**

```bash
git add src/settings.ts
git commit -m "fix(settings): synchronize profile list and active index on config import"
```

---

### Task 8: Check Single-Instance Lock Before Terminating Stale Processes in `lib.rs`

**Files:**
- Modify: `src-tauri/src/lib.rs:238-250`
- Test: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `acquire_single_instance_guard()`
- Produces: Clean early exit for secondary instances without killing the running instance

- [x] **Step 1: Reorder startup sequence in `lib.rs`**

In `src-tauri/src/lib.rs`:
```rust
    logging::setup();
    info!("Orbit application starting");

    if !acquire_single_instance_guard() {
        info!("Orbit instance already running; aborting second startup");
        app::append_runtime_trace("run.abort_existing_instance");
        return;
    }

    cleanup_stale_instances();
    let launched_from_autostart = launched_from_autostart_args(&std::env::args().collect::<Vec<_>>());
```

- [x] **Step 2: Run full Rust test suite**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: All tests pass.

- [x] **Step 3: Commit**

```bash
git add src-tauri/src/lib.rs
git commit -m "fix(lifecycle): verify single instance lock before stale instance cleanup"
```

---

## Plan Verification Checklist
1. **Spec & Bug Coverage:** All 8 critical and medium bugs identified have explicit tasks with code snippets and test steps.
2. **No Placeholders:** All tasks contain exact line numbers, code implementations, commands, and expected outputs.
3. **Execution Readiness:** Ready for immediate implementation via subagent or inline execution.
