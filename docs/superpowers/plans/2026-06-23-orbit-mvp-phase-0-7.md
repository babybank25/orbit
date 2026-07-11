# Orbit MVP Phase 0-7 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Orbit complete and reliable for `plan.md` Phases 0-7 with real trigger, overlay, config, disabled app suppression, action execution, tray integration, and release verification.

**Architecture:** Keep Orbit's existing MVP product shape and refactor the core runtime into clearer responsibilities. The highest-risk path is the Windows input/runtime boundary, so implementation starts with hook correctness and runtime state flow, then layers disabled app suppression, action hardening, and final verification.

**Tech Stack:** Rust, Tauri 2, Windows API, TypeScript, Vite, HTML/CSS

---

## File Structure

- Modify: `src-tauri/src/hook.rs`
  - Mouse hook capture, suppression policy, injected-event handling.
- Modify: `src-tauri/src/trigger_loop.rs`
  - Runtime orchestration, current-config reads, disabled app gating.
- Modify: `src-tauri/src/input/trigger_state.rs`
  - Trigger state transitions and tests.
- Create: `src-tauri/src/foreground.rs`
  - Foreground executable detection and disabled-app matching helpers.
- Modify: `src-tauri/src/lib.rs`
  - Register new module if needed.
- Modify: `src-tauri/src/commands.rs`
  - Validate before save, open config folder behavior.
- Modify: `src-tauri/src/config/validate.rs`
  - Config validation coverage and normalization rules as needed.
- Modify: `src-tauri/src/runner.rs`
  - Harden action execution paths and logging.
- Modify: `src-tauri/src/tray.rs`
  - Ensure tray actions affect live runtime state correctly.
- Modify: `src-tauri/src/logging.rs`
  - Ensure required events are logged cleanly.
- Modify: `src/settings.ts`
  - Keep settings UI bound to real config behavior.
- Modify: `settings.html`
  - Small MVP-safe UI corrections only where behavior depends on it.
- Test: `src-tauri/src/hook.rs`
- Test: `src-tauri/src/input/trigger_state.rs`
- Test: `src-tauri/src/foreground.rs`
- Test: `src-tauri/src/config/validate.rs`

### Task 1: Runtime config and disabled-app foundation

**Files:**
- Create: `src-tauri/src/foreground.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/trigger_loop.rs`
- Test: `src-tauri/src/foreground.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_disabled_app_case_insensitively() {
        let disabled = vec!["VALORANT.EXE".to_string(), "blender.exe".to_string()];
        assert!(is_disabled_app("valorant.exe", &disabled));
        assert!(is_disabled_app("Blender.exe", &disabled));
        assert!(!is_disabled_app("code.exe", &disabled));
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test foreground::tests::matches_disabled_app_case_insensitively -- --nocapture`  
Expected: FAIL because `foreground.rs` and `is_disabled_app` do not exist yet.

- [ ] **Step 3: Write minimal implementation**

```rust
// src-tauri/src/foreground.rs
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::ProcessStatus::K32GetModuleFileNameExW;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub fn is_disabled_app(exe_name: &str, disabled_apps: &[String]) -> bool {
    disabled_apps
        .iter()
        .any(|item| item.eq_ignore_ascii_case(exe_name))
}

pub fn get_foreground_executable_name() -> Option<String> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd == HWND(std::ptr::null_mut()) {
        return None;
    }

    let mut process_id = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    }
    if process_id == 0 {
        return None;
    }

    let process = unsafe {
        OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, process_id).ok()?
    };

    let mut buffer = [0u16; 260];
    let len =
        unsafe { K32GetModuleFileNameExW(process, None, &mut buffer) } as usize;
    unsafe {
        let _ = CloseHandle(process);
    }
    if len == 0 {
        return None;
    }

    let path = String::from_utf16_lossy(&buffer[..len]);
    std::path::Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
}
```

- [ ] **Step 4: Wire it into runtime gating**

```rust
// trigger_loop.rs inside ShowOverlay handling path
let current_config = {
    let state = app_handle.state::<std::sync::Mutex<AppConfig>>();
    state.lock().ok().map(|cfg| cfg.clone())
};

if let Some(cfg) = current_config {
    if let Some(exe_name) = crate::foreground::get_foreground_executable_name() {
        if crate::foreground::is_disabled_app(&exe_name, &cfg.disabled_apps) {
            tracing::info!("Suppressed overlay for disabled app: {}", exe_name);
            continue;
        }
    }
}
```

- [ ] **Step 5: Run tests**

Run: `cargo test foreground::tests::matches_disabled_app_case_insensitively -- --nocapture`  
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/foreground.rs src-tauri/src/lib.rs src-tauri/src/trigger_loop.rs
git commit -m "feat: add foreground app suppression"
```

### Task 2: Live runtime config instead of stale startup clones

**Files:**
- Modify: `src-tauri/src/trigger_loop.rs`
- Modify: `src-tauri/src/input/trigger_state.rs`
- Test: `src-tauri/src/input/trigger_state.rs`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn updates_state_machine_config_at_runtime() {
    let mut sm = TriggerStateMachine::new(180, 24.0, 8);
    sm.update_config(500, 40.0, 4);
    assert_eq!(sm.hold_ms(), 500);
    assert_eq!(sm.deadzone_px(), 40.0);
    assert_eq!(sm.items(), 4);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test input::trigger_state::tests::updates_state_machine_config_at_runtime -- --nocapture`  
Expected: FAIL because update/getter methods do not exist.

- [ ] **Step 3: Write minimal implementation**

```rust
impl TriggerStateMachine {
    pub fn update_config(&mut self, hold_ms: u64, deadzone_px: f64, items: u8) {
        self.hold_ms = hold_ms;
        self.deadzone_px = deadzone_px;
        self.items = items;
    }

    pub fn hold_ms(&self) -> u64 { self.hold_ms }
    pub fn deadzone_px(&self) -> f64 { self.deadzone_px }
    pub fn items(&self) -> u8 { self.items }
}
```

- [ ] **Step 4: Update runtime loop to read fresh config**

```rust
let current_config = {
    let state = app_handle.state::<std::sync::Mutex<AppConfig>>();
    match state.lock() {
        Ok(cfg) => cfg.clone(),
        Err(_) => continue,
    }
};

state_machine.update_config(
    current_config.trigger.hold_ms,
    current_config.trigger.deadzone_px,
    current_config.overlay.items,
);
```

- [ ] **Step 5: Run tests**

Run: `cargo test input::trigger_state::tests::updates_state_machine_config_at_runtime -- --nocapture`  
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/trigger_loop.rs src-tauri/src/input/trigger_state.rs
git commit -m "fix: use live config in trigger loop"
```

### Task 3: Config save/reload hardening

**Files:**
- Modify: `src-tauri/src/commands.rs`
- Modify: `src-tauri/src/config/validate.rs`
- Test: `src-tauri/src/config/validate.rs`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn rejects_invalid_hold_ms() {
    let mut cfg = crate::config::defaults::default_config();
    cfg.trigger.hold_ms = 10;
    assert!(validate_config(&cfg).is_err());
}
```

- [ ] **Step 2: Run test to verify it fails if coverage is missing**

Run: `cargo test config::validate::tests::rejects_invalid_hold_ms -- --nocapture`  
Expected: PASS if already covered; if so, add the next failing test for save path validation.

- [ ] **Step 3: Add failing save-path test or assertion target**

```rust
// target behavior
// save_config must call validate_config(&new_config) before writing to disk or memory
```

- [ ] **Step 4: Write minimal implementation**

```rust
#[tauri::command]
pub fn save_config(new_config: AppConfig, state: State<Mutex<AppConfig>>) -> Result<(), String> {
    crate::config::validate::validate_config(&new_config)
        .map_err(|e| format!("Validation error: {}", e))?;

    // existing write + state update path
}
```

- [ ] **Step 5: Fix open-config behavior**

```rust
#[tauri::command]
pub fn open_config_path() -> Result<(), String> {
    if let Some(orbit_dir) = get_orbit_dir() {
        open::that(orbit_dir).map_err(|e| format!("Open error: {}", e))?;
    }
    Ok(())
}
```

- [ ] **Step 6: Run tests**

Run: `cargo test config::validate -- --nocapture`  
Expected: PASS

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/config/validate.rs
git commit -m "fix: validate config before persisting"
```

### Task 4: Action execution reliability

**Files:**
- Modify: `src-tauri/src/runner.rs`
- Test: `src-tauri/src/runner.rs` or helper unit tests

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn parses_hotkey_tokens_consistently() {
    let tokens = parse_hotkey("ctrl+shift+p").unwrap();
    assert_eq!(tokens, vec!["ctrl", "shift", "p"]);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test runner::tests::parses_hotkey_tokens_consistently -- --nocapture`  
Expected: FAIL because parser/helper does not exist.

- [ ] **Step 3: Write minimal implementation**

```rust
fn parse_hotkey(input: &str) -> Result<Vec<String>, String> {
    let tokens: Vec<String> = input
        .split('+')
        .map(|part| part.trim().to_ascii_lowercase())
        .filter(|part| !part.is_empty())
        .collect();

    if tokens.is_empty() {
        return Err("Hotkey cannot be empty".to_string());
    }
    Ok(tokens)
}
```

- [ ] **Step 4: Route action execution through explicit helpers**

```rust
fn run_open_target(value: &str) -> Result<(), String> { /* open::that */ }
fn run_hotkey(value: &str) -> Result<(), String> { /* parse then enigo */ }
fn run_paste_text(value: &str) -> Result<(), String> { /* enigo text */ }
```

- [ ] **Step 5: Run tests**

Run: `cargo test runner::tests -- --nocapture`  
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/runner.rs
git commit -m "refactor: harden action execution paths"
```

### Task 5: Tray/runtime integration and cleanup

**Files:**
- Modify: `src-tauri/src/tray.rs`
- Modify: `src-tauri/src/logging.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: Review tray menu behavior against `plan.md`**

```text
Required runtime behaviors:
- Reload config updates in-memory state
- Open config folder opens Orbit config directory
- Quit stops hook and exits cleanly
```

- [ ] **Step 2: Remove or justify non-MVP items**

```text
Decide whether autostart remains in tray for this MVP round.
If kept, ensure it does not break required items.
If removed, simplify menu to the MVP-safe set.
```

- [ ] **Step 3: Ensure logging covers required lifecycle points**

```text
Add or verify logs for:
- app start
- config path/load result
- hook install/remove
- overlay suppression
- action execute success/failure
- app shutdown
```

- [ ] **Step 4: Run verification**

Run: `cargo test -- --nocapture`  
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/tray.rs src-tauri/src/logging.rs src-tauri/src/lib.rs
git commit -m "refactor: align tray and logging with mvp runtime"
```

### Task 6: Final verification and release build

**Files:**
- Modify: any touched files from prior tasks

- [ ] **Step 1: Run formatter**

Run: `cargo fmt`  
Expected: no output

- [ ] **Step 2: Run lints**

Run: `cargo clippy -- -D warnings`  
Expected: PASS

- [ ] **Step 3: Run Rust tests**

Run: `cargo test`  
Expected: PASS

- [ ] **Step 4: Run frontend build**

Run: `npm run build`  
Expected: PASS

- [ ] **Step 5: Run release build**

Run: `cargo build --release`  
Expected: PASS

- [ ] **Step 6: Manual smoke test**

```text
Verify:
- trigger open/cancel
- trigger execute
- disabled app suppression
- config save + tray reload
- quit + relaunch
```

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src src settings.html docs/superpowers/specs/2026-06-23-orbit-mvp-phase-0-7-design.md docs/superpowers/plans/2026-06-23-orbit-mvp-phase-0-7.md
git commit -m "feat: complete orbit mvp stabilization"
```
