# Orbit System Tray & GUI Opening Fixes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Restore full accessibility of Orbit's GUI settings window via both System Tray single left-click and second-instance launch (`Orbit.exe`), and fix Tray Icon visual contrast on Windows 11 dark taskbars.

**Architecture:**
1. **Single-Instance IPC:** Allow `tauri_plugin_single_instance` to handle duplicate instance launches over named pipes so Instance 2 reliably notifies Instance 1 to unminimize, show, and focus `main` before exiting. Move `cleanup_stale_instances` into `setup` so only the primary instance performs cleanup.
2. **Tray Interaction & Restore:** Configure `TrayIconBuilder` in `tray.rs` with `show_menu_on_left_click(false)` and handle `TrayIconEvent::Click` for the left mouse button to immediately call `show_main_window`. In `show_main_window`, call `win.unminimize()`, `win.show()`, and `win.set_focus()`.
3. **High-Contrast Tray Asset:** Generate a 32×32 `tray-icon.png` with transparent background (alpha = 0) and high-contrast, fully opaque (alpha = 255) foreground geometric rings and radial points (white `#FFFFFF` and vivid lavender `#C084FC`), eliminating Win32 1-bit mask corruption and ensuring high visibility on Windows 11 taskbars.

**Tech Stack:** Rust (Tauri 2, `windows-rs 0.58`, `image 0.25`), TypeScript, Vite.

**Spec:** [docs/superpowers/specs/2026-06-23-orbit-mvp-phase-0-7-design.md](file:///D:/Orbit/docs/superpowers/specs/2026-06-23-orbit-mvp-phase-0-7-design.md)

## Global Constraints
- Target platform: Windows 10/11 (MSVC toolchain)
- Never break background mouse hook or radial menu activation
- Maintain 84+ passing Rust tests
- Pure binary alpha in tray PNG (all pixels either alpha=0 or alpha=255)

---

### Task 1: Fix Single-Instance IPC Wake-up and Window Restore in `lib.rs`

**Files:**
- Modify: `src-tauri/src/lib.rs:235-290`
- Test: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `tauri_plugin_single_instance::init`
- Produces: Reliable IPC wake-up from Instance 2 to Instance 1, unminimizing and focusing `main` window

- [x] **Step 1: Write test for single instance window restore logic**

In `src-tauri/src/lib.rs` tests:
```rust
#[test]
fn test_stale_orbit_path_does_not_match_different_executable() {
    let stale_paths = StalePathSet {
        self_path: "C:\\Program Files\\Orbit\\Orbit.exe".to_string(),
        debug_path: None,
        legacy_path: None,
    };
    assert!(!is_stale_orbit_path("C:\\Windows\\System32\\calc.exe", &stale_paths));
}
```

- [x] **Step 2: Run test to verify it passes**

Run: `cmd.exe /c "\"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat\" && cargo test --manifest-path src-tauri/Cargo.toml test_stale_orbit_path_does_not_match_different_executable"`
Expected: PASS

- [x] **Step 3: Modify `lib.rs` startup sequence and `single_instance` callback**

In `src-tauri/src/lib.rs`:
1. In `run()`:
Remove early exit `if !acquire_single_instance_guard() { return; }` before Tauri builder initialization.
Instead, register `tauri_plugin_single_instance::init` directly so the second instance connects to the first instance's pipe and triggers the callback:
```rust
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            info!("Second Orbit instance invoked; focusing and unminimizing main window");
            app::append_runtime_trace("single_instance.second_instance_received");

            if let Some(main_window) = app.get_webview_window("main") {
                let _ = main_window.unminimize();
                let _ = main_window.show();
                let _ = main_window.set_focus();
            }

            if let Some(overlay_window) = app.get_webview_window("overlay") {
                let _ = overlay_window.hide();
            }
        }))
```
2. Move `cleanup_stale_instances()` and `acquire_single_instance_guard()` inside `app_handle.setup()` so it only runs in the primary instance.

- [x] **Step 4: Run cargo check**

Run: `cmd.exe /c "\"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat\" && cargo check --manifest-path src-tauri/Cargo.toml"`
Expected: Success with 0 errors.

- [x] **Step 5: Commit**

```bash
git add src-tauri/src/lib.rs
git commit -m "fix(lifecycle): restore single instance IPC wake-up and window unminimize"
```

---

### Task 2: Enable Single Left-Click and Unminimize in `tray.rs`

**Files:**
- Modify: `src-tauri/src/tray.rs:20-25`, `src-tauri/src/tray.rs:72-157`
- Test: `src-tauri/src/tray.rs`

**Interfaces:**
- Consumes: `tauri::tray::TrayIconEvent::Click`, `tauri::tray::TrayIconEvent::DoubleClick`
- Produces: Immediate window display and unminimize on single left-click

- [x] **Step 1: Update `show_main_window` to call `unminimize()`**

In `src-tauri/src/tray.rs`:
```rust
fn show_main_window<R: Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}
```

- [x] **Step 2: Configure `TrayIconBuilder` for single left-click**

In `src-tauri/src/tray.rs`:
```rust
    let _tray = TrayIconBuilder::new()
        .icon(load_tray_icon())
        .icon_as_template(false)
        .tooltip("Orbit — Radial Command Wheel")
        .show_menu_on_left_click(false)
        .menu(&menu)
...
        .on_tray_icon_event(|tray, event| {
            match event {
                tauri::tray::TrayIconEvent::Click {
                    button: tauri::tray::MouseButton::Left,
                    button_state: tauri::tray::MouseButtonState::Up,
                    ..
                } => {
                    show_main_window(tray.app_handle());
                }
                tauri::tray::TrayIconEvent::DoubleClick {
                    button: tauri::tray::MouseButton::Left,
                    ..
                } => {
                    show_main_window(tray.app_handle());
                }
                _ => {}
            }
        })
        .build(app)?;
```

- [x] **Step 3: Run full Rust test suite**

Run: `cmd.exe /c "\"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat\" && cargo test --manifest-path src-tauri/Cargo.toml"`
Expected: All 84+ tests pass.

- [x] **Step 4: Commit**

```bash
git add src-tauri/src/tray.rs
git commit -m "fix(tray): enable single left-click to open and unminimize main window"
```

---

### Task 3: Redesign High-Contrast Binary-Alpha `tray-icon.png`

**Files:**
- Modify: `src-tauri/icons/tray-icon.png`
- Script: `scripts/generate_tray_icon.py`

**Interfaces:**
- Consumes: 32×32 RGBA canvas
- Produces: PNG with 100% transparent background (`alpha = 0`) and high-contrast white & lavender geometry (`alpha = 255`)

- [x] **Step 1: Create python script to generate high-contrast 32×32 binary-alpha tray icon**

Write `scripts/generate_tray_icon.py`:
```python
from PIL import Image, ImageDraw

# Create 32x32 RGBA image
img = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
draw = ImageDraw.Draw(img)

# Center is (15.5, 15.5)
# Draw outer high-contrast white ring (radius 13)
# Bounding box [2, 2, 29, 29]
draw.ellipse([2, 2, 29, 29], outline=(255, 255, 255, 255), width=2)

# Draw inner lavender radial orbit circle (radius 7)
# Bounding box [8, 8, 23, 23]
draw.ellipse([8, 8, 23, 23], outline=(192, 132, 252, 255), width=2)

# Draw bright center core dot (radius 3)
# Bounding box [13, 13, 18, 18]
draw.ellipse([13, 13, 18, 18], fill=(255, 255, 255, 255))

# 4 directional satellite markers at N, S, E, W
draw.point([(15, 4), (16, 4)], fill=(192, 132, 252, 255))
draw.point([(15, 27), (16, 27)], fill=(192, 132, 252, 255))
draw.point([(4, 15), (4, 16)], fill=(192, 132, 252, 255))
draw.point([(27, 15), (27, 16)], fill=(192, 132, 252, 255))

# Ensure strict binary alpha: 0 or 255
pixels = img.load()
for y in range(32):
    for x in range(32):
        r, g, b, a = pixels[x, y]
        if a > 0:
            pixels[x, y] = (r, g, b, 255)
        else:
            pixels[x, y] = (0, 0, 0, 0)

img.save("src-tauri/icons/tray-icon.png", format="PNG")
print("Saved high-contrast binary-alpha src-tauri/icons/tray-icon.png")
```

- [x] **Step 2: Execute generator script**

Run: `python scripts/generate_tray_icon.py`
Expected: Output confirms icon generated and saved.

- [x] **Step 3: Verify binary alpha and resolution of generated asset**

Run verification command:
`python -c "from PIL import Image; img = Image.open('src-tauri/icons/tray-icon.png'); assert img.size == (32, 32); alphas = set(p[3] for p in img.getdata()); assert alphas.issubset({0, 255}); print('Verified: size=32x32, binary alpha=', alphas)"`
Expected: `Verified: size=32x32, binary alpha= {0, 255}`

- [x] **Step 4: Commit**

```bash
git add src-tauri/icons/tray-icon.png scripts/generate_tray_icon.py
git commit -m "style(icons): replace tray icon with high-contrast binary-alpha geometry"
```

---

### Task 4: Build No-Bundle and End-to-End Verification

**Files:**
- Output: `src-tauri/target/release/Orbit.exe`

- [x] **Step 1: Run complete release build**

Run: `cmd.exe /c "\"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat\" && npm run build:release"`
Expected: Build succeeds with `Built application at: D:\Orbit\src-tauri\target\release\Orbit.exe`.

- [x] **Step 2: Verify git status and documentation**

Run: `git status`
Expected: Working tree clean.

---

## Plan Verification Checklist
1. **Spec Coverage:** Resolves tray visibility, left-click menu conflict, `unminimize()` omission, and single-instance IPC wake-up.
2. **No Placeholders:** Contains exact Rust code, Python script, build commands, and assertions.
3. **Execution Readiness:** Ready for Subagent-Driven or Inline execution.
