# Orbit Context

อัปเดตล่าสุด: 2026-06-26

ไฟล์นี้เขียนไว้สำหรับคนใหม่ที่ต้องมารับช่วงโปรเจค `Orbit` และโดยเฉพาะคนที่ต้องไล่บัค `overlay ค้างกลางจอ`, `input เพี้ยน`, `หลาย instance ซ้อน`, และ `runtime state สกปรก`

## 1. เป้าหมายของโปรเจค

`Orbit` คือ Windows-only radial command utility

flow ตาม `plan.md`

1. ผู้ใช้กด `left + right mouse hold`
2. backend ตรวจ threshold
3. overlay โผล่ใกล้ cursor
4. ผู้ใช้ลากไปทิศทางที่ต้องการ
5. ผู้ใช้ปล่อยปุ่ม
6. backend execute action
7. overlay ต้องหายทันที

priority ตาม `plan.md`

1. low-latency trigger feel
2. reliable cancellation
3. minimal CPU/memory overhead
4. simple configuration
5. clean internal architecture
6. UI polish

ข้อสำคัญ:

- frontend มีหน้าที่ render เป็นหลัก
- backend Rust ต้องเป็นเจ้าของ input hook, trigger state, config, app detection, action execution, logging

## 2. โครงสร้าง repo

root ที่เกี่ยวจริง

- `plan.md`
- `index.html` = overlay shell
- `settings.html` = settings shell
- `src/main.ts` = overlay frontend logic
- `src/settings.ts` = settings frontend logic
- `src-tauri/tauri.conf.json` = Tauri windows config
- `src-tauri/src/lib.rs` = app entrypoint / window setup / single-instance / cleanup stale / autostart / close behavior
- `src-tauri/src/hook.rs` = low-level global mouse hook **และ keyboard hook** + activation trigger decision
- `src-tauri/src/input/trigger_state.rs` = trigger state machine
- `src-tauri/src/input/direction.rs` = sector math (`calculate_direction`) + dead helper (`calculate_item_hit_direction`)
- `src-tauri/src/trigger_loop.rs` = event loop ที่รับจาก hook แล้วสั่ง overlay/action
- `src-tauri/src/overlay.rs` = overlay window control
- `src-tauri/src/runner.rs` = execute action
- `src-tauri/src/foreground.rs` = foreground exe detection + disabled apps matching
- `src-tauri/src/commands.rs` = Tauri commands สำหรับ settings UI (get/save config, open path, system status)
- `src-tauri/src/config/*` = model/default/load/validate
- `src-tauri/src/tray.rs` = system tray (รวม autostart toggle)
- `src-tauri/src/logging.rs` = tracing subscriber setup
- `src-tauri/src/app.rs` = app-data paths และ runtime trace helper

## 3. Build / Run commands

ใช้บ่อย

- frontend build: `npm run build`
- Rust unit tests: `cargo test`
- frontend overlay hit-test regression: `npm run test:overlay-hit`
- frontend overlay event-state regression: `npm run test:overlay-event`
- source hygiene regression: `npm run test:hygiene`
- workflow contract regression: `npm run test:workflow`
- lint: `cargo clippy -- -D warnings`
- release build ที่ถูกต้องสำหรับ app ใช้งานจริง: `npm run build:release` หรือ `npx tauri build --no-bundle`
- release exe หลักที่ต้องเปิดทดสอบ: `D:/Orbit/src-tauri/target/release/Orbit.exe`
- repo นี้กำหนด policy เป็น **no bundle only** จึงไม่สร้าง NSIS/MSI installer ใน release workflow ปกติ

ห้ามใช้ `cargo build --release` อย่างเดียวเพื่อทดสอบ app จริง เพราะ binary แบบนั้นอาจยังโหลด `devUrl` (`http://127.0.0.1:1420`) และเจอ `ERR_CONNECTION_REFUSED` ถ้าไม่มี dev server รันอยู่ ต้องใช้ Tauri build pipeline แบบ `--no-bundle` เพื่อฝัง production frontend assets จาก `D:/Orbit/dist` เข้า app โดยไม่สร้าง installer

Tauri config

- `main` window โหลด `/settings.html`
- `overlay` window โหลด `/index.html`
- overlay ตั้ง `transparent`, `alwaysOnTop`, `skipTaskbar`, `decorations=false`

ข้อควรระวังสำคัญ:

- ระหว่าง debug เคยมี build ออกไปที่ path อื่น ทำให้ผู้ใช้ทดสอบคนละ binary กับที่เพิ่งแก้
- ตอนนี้ต้องถือ `D:/Orbit/src-tauri/target/release/Orbit.exe` เป็น release binary หลัก
- ชื่อไฟล์ที่ถูกต้องจาก Tauri คือ `Orbit.exe` ตัว O ใหญ่ แม้ Windows จะ case-insensitive ก็ตาม ให้ใช้ path นี้เสมอเพื่อเลี่ยงสับสนกับ artifact เก่า
- ถ้าจะ rebuild release ต้องปิด `Orbit.exe` ก่อน ไม่งั้น Windows จะ lock ไฟล์แล้ว build ทับไม่สำเร็จ

## 4. Runtime paths

app data path

- config: `C:/Users/<user>/AppData/Roaming/Orbit/config.json`
- log: `C:/Users/<user>/AppData/Roaming/Orbit/logs/orbit.log`
- runtime trace: `C:/Users/<user>/AppData/Roaming/Orbit/logs/orbit-runtime-trace.log`

หมายเหตุสำคัญ:

- ปัจจุบัน `orbit.log` เคยถูกพบว่า length = `0`
- อย่า assume ว่า tracing เดิมให้หลักฐานพอ
- ถ้าจะทำ trace runtime ต่อ ให้ใช้ไฟล์แยก หรือเปลี่ยนวิธี append ที่ไม่ชน file handle เดิม

## 5. Startup flow

startup path หลักอยู่ใน `src-tauri/src/lib.rs`

ลำดับคร่าว ๆ

1. `logging::setup()`
2. `cleanup_stale_instances()` — kill process ที่ path ตรงกับ release/debug/legacy exe
3. ตรวจ `--orbit-autostart` argument (`launched_from_autostart_args`)
4. `acquire_single_instance_guard()`
5. `config::load_or_create_config()`
6. `hook::apply_trigger_config()` — apply trigger config เข้า hook runtime ก่อน build
7. build `tauri::Builder`
8. register plugins: `opener`, `single_instance`, `autostart`
9. setup:
   - create tray
   - hide + setup overlay window
   - start trigger loop
   - show main window (ยกเว้นเปิดจาก autostart → start แบบ hidden)
10. on main-window close:
   - `window.hide()`
   - `api.prevent_close()` (hide-to-tray)

ข้อสังเกตสำคัญ:

- **โค้ดปัจจุบันปุ่ม X = hide-to-tray** (`MainWindowCloseAction::HideToTray`) ไม่ใช่ exit แล้ว
- exit จริงเกิดผ่าน tray menu "Quit Orbit" เท่านั้น (`stop_hook()` + `app.exit(0)`)
- ก่อนหน้านี้เคยลองให้ X = exit เพื่อลด stale instance แต่ตอนนี้กลับมา hide-to-tray
- ตัวลด stale instance ปัจจุบันคือ `cleanup_stale_instances()` ตอน startup + single-instance lock
- ถ้าเจอ stale instance สะสม ต้องดู cleanup path กับ lock ก่อน ไม่ใช่ close behavior

## 6. Single-instance implementation ปัจจุบัน

อยู่ใน `src-tauri/src/lib.rs`

มี 2 ชั้น

1. file lock:
   - `orbit.instance.lock`
   - `fs2::FileExt::try_lock_exclusive()`
2. `tauri_plugin_single_instance`

พฤติกรรมที่เจอจริงระหว่าง debug

- เครื่องสามารถมี `Orbit.exe` หลายตัวพร้อมกัน
- เครื่องสามารถมี `tauri-app.exe` debug หลายตัวพร้อมกัน
- บางครั้ง `taskkill` และ `Get-Process` ให้ผลไม่สอดคล้องกัน
- นี่ทำให้ runtime test ของบัค overlay เชื่อถือได้ยาก

root-cause candidate ระดับสูง:

- single-instance path ปัจจุบัน “ไม่ trustworthy”
- close-to-tray behavior ทำให้ user คิดว่าปิดแล้ว ทั้งที่ process ยังอยู่
- การ launch exe ซ้ำใน session เดิมทำให้มี chance เกิด instance drift

## 7. Config system

backend model อยู่ใน `src-tauri/src/config/model.rs`

current schema ที่ใช้อยู่ตอนนี้:

- Rust `ActionConfig` ใช้ field ชื่อ `value`
- frontend `src/settings.ts` ใช้ field ชื่อ `value`
- config file ใน AppData ปัจจุบันก็ใช้ `value`
- `OverlayConfig.animation_speed` และ `OverlayConfig.hover_effects` มี serde default ตอน deserialize config เก่า
- user config ที่มี `actions: {}` ต้องคง empty หลัง load/migration ห้ามเติม default actions กลับมา

ข้อควรระวัง:

- ระหว่างการ debug เคยมี hypothesis เรื่อง `val` vs `value`
- สภาพโค้ดปัจจุบัน field ตรงกันแล้ว
- ถ้าเห็น config parse fail ในอนาคต ให้ดู evidence ใหม่ก่อน อย่า assume จาก hypothesis เก่า
- ถ้าเพิ่ม field ใหม่ใน config ให้เพิ่ม migration/default ที่ preserve user data ก่อน ไม่งั้น `loader.rs` อาจ fallback default ทั้งก้อน

## 8. Trigger pipeline

### 8.1 Hook layer

อยู่ที่ `src-tauri/src/hook.rs`

หน้าที่

- ติดตั้งทั้ง `WH_MOUSE_LL` (`mouse_proc`) และ `WH_KEYBOARD_LL` (`keyboard_proc`) ใน thread เดียว
- แปลง Win32 message เป็น `MouseEvent`
- ตัดสิน activation ตาม trigger config แล้วส่ง `HookEvent` เข้า channel ไป `trigger_loop`
- `HookEvent` มี 3 ชนิด: `Mouse`, `ActivationStart`, `ActivationEnd`
- ใช้ atomics เก็บ:
  - `OVERLAY_ACTIVE`
  - `ACTIVATION_ACTIVE`
  - `HOOK_TID`
  - `LEFT_DOWN`, `RIGHT_DOWN`, `COMBO_CONSUMED`
- เก็บ runtime trigger config ใน `RUNTIME_TRIGGER_CONFIG` (Mutex) อัปเดตผ่าน `apply_trigger_config()`

activation trigger 3 แบบ (จาก config `activation_trigger_type`)

- `MouseCombo`: LeftRightClick (default), MiddleMouse, MouseButton4/5, DoubleRightClick
- `ModifierMouse`: modifier key + mouse button เช่น Ctrl + RightClick
- `KeyboardShortcut`: ใช้ `keyboard_proc` + `decide_shortcut_event()` (ออก StartActivation/EndActivation/BlockEvent/PassThrough)

policy ปัจจุบัน

- injected events ถูก ignore (mouse `flags & 1`, keyboard `flags & 0x10`)
- `WM_MOUSEMOVE` ส่งเข้า channel เฉพาะตอน overlay/activation active, ไม่ block
- `WM_MOUSEWHEEL` ยัง block ตอน overlay/activation active
- ButtonDown ถูก block ตอน overlay/activation, **ButtonUp ปล่อยผ่าน** เพื่อกัน stuck OS mouse state
- LeftRightClick combo ใช้ `COMBO_CONSUMED` กัน trigger ซ้ำจนกว่าปล่อยทั้งสองปุ่ม
- มี `clear_trigger_capture()` (reset `ACTIVATION_ACTIVE`) และ `reset_mouse_states()` (reset ปุ่ม + combo) หลัง execute/cancel

ข้อสังเกต:

- `mouse_proc` เป็น function ที่ complexity สูงสุดใน backend
- cognitive complexity สูงมาก
- เป็นจุดเสี่ยงอันดับหนึ่งของ runtime input bug
- low-level hook ต้องติดตั้งด้วย module handle จริงจาก `GetModuleHandleW(None)` ไม่ใช่ `HINSTANCE(null)` ไม่งั้นบางรอบ hook path ไม่ขึ้นจริง

### 8.2 State machine layer

อยู่ที่ `src-tauri/src/input/trigger_state.rs`

states หลัก

- `Idle`
- `Pending`
- `OverlayVisible`

commands ที่ emit ออกมา

- `ShowOverlay`
- `UpdateSelection`
- `Execute`
- `Cancel`

behavior ที่เพิ่มเข้ามาระหว่าง debug

- การ reconcile ปุ่มที่หลุดทำใน `hook.rs` (atomics `LEFT_DOWN`/`RIGHT_DOWN` + `reset_mouse_states()`) ไม่ได้อยู่ใน state machine แล้ว
- state machine ไม่มี `reconcile_buttons()` แล้ว; API หลักคือ `start_activation`, `end_activation`, `handle_event`, `tick`, `update_config`, `reset_to_idle`
- overlay timeout:
  - `MAX_OVERLAY_VISIBLE_MS = 5_000` ถ้า visible เกิน 5 วิจะ `Cancel`
- flow trigger ที่ถูกต้องตาม `plan.md` คือ:
  - กดซ้าย+ขวาค้าง
  - รอครบ `hold_ms`
  - ค่อย `ShowOverlay`
  - ลากพ้น deadzone แล้วเลือกตามทิศจาก sector
  - ปล่อยปุ่มแล้วค่อย `Execute/Cancel`

ข้อสังเกต:

- state machine เองมี unit tests เยอะและค่อนข้างโอเค
- แต่ปัญหาจริงอาจอยู่ “ก่อนเข้า state machine” หรือ “หลัง emit command”
- selection ปัจจุบันใช้ `calculate_direction(dx, dy, items)` (sector) + filter ด้วย `active_directions` หลังพ้น `deadzone_px`
- `calculate_item_hit_direction()` ใน `direction.rs` **เป็น dead code** (ยังมี test แต่ไม่มี caller จริง) ถ้าจะลบต้องลบ test ด้วย

### 8.3 Trigger loop layer

อยู่ที่ `src-tauri/src/trigger_loop.rs`

หน้าที่

1. เรียก `start_mouse_hook`
2. รับ event จาก channel
3. update config ทุก loop
4. ส่ง event เข้า state machine
5. forward mouse move coordinate ไป frontend เป็น `overlay-pointer-move` ตอน overlay visible
6. map command -> overlay/action

current behavior ที่สำคัญ

- ตอน `ShowOverlay`:
  - เช็ก foreground exe
  - ถ้าอยู่ใน disabled apps -> suppress
  - set `overlay_active = true`
  - show overlay
- ตอน `Execute` / `Cancel`:
  - set `overlay_active = false`
  - `clear_trigger_capture()`
  - hide overlay
- config sync ทุก tick รวมถึง `overlay.radius_px` และ active action directions ดังนั้นลบ action แล้ว state machine จะไม่เลือก slot นั้น

ข้อสังเกต:

- file นี้เป็น orchestration center
- ถ้า overlay ค้าง:
  - ต้องดูว่าคำสั่ง `Cancel/Execute` ไม่เกิด
  - หรือเกิดแล้ว แต่ `overlay::hide_overlay()` ไม่ได้ผล
  - หรือมีหลาย instance ที่ instance หนึ่ง hide แต่อีก instance ยัง show อยู่
- `GetAsyncKeyState` เคยเป็น root cause จริงของอาการ "overlay เปิดแล้วหายทันที" เพราะตอน hook block chord อยู่ Win32 key state ที่อ่านกลับมาไม่ตรงกับ state ที่ hook จับไว้
- frontend hover visual กับ backend execution ตอนนี้ใช้ sector workflow เดียวกัน: ลากพ้น deadzone แล้วเลือกตามทิศ ไม่ต้องเอาเมาส์ไปทับวง item เป๊ะ

## 9. Overlay control

backend: `src-tauri/src/overlay.rs`

functions สำคัญ

- `setup_overlay`
- `show_overlay`
- `update_overlay_selection`
- `hide_overlay`

สิ่งที่ทำอยู่แล้ว

- `set_focusable(false)`
- `set_ignore_cursor_events(true)`
- set Win32 extended styles:
  - layered
  - toolwindow
  - topmost
- hide แล้ว reposition offscreen ตอน hide

frontend: `index.html` + `src/main.ts`

สิ่งที่ทำอยู่แล้ว

- disable `contextmenu`, `mousedown`, `mouseup`, `click`, `auxclick`
- render item positions จาก payload
- overlay frontend ไม่เป็นเจ้าของ state หลัก
- overlay frontend ไม่พึ่ง CSS `:hover` เป็น source หลักแล้ว
- `src/main.ts` track ทั้ง `hoveredItemId` และ `selectedItemId`
- `src/main.ts` ให้ backend `selected` เป็น source of truth ของ visual selected state; local hover ใช้เฉพาะตอน backend ยังไม่ได้เลือก direction
- `src/main.ts` ลบ `.radial-item` เดิมทั้งหมดก่อน render payload ใหม่ทุกครั้ง เพื่อตัด stale DOM หลัง save/delete/reload
- `src/main.ts` expose `window.__orbitApplyOverlayPayload(payload, mode)` ให้ Rust apply payload ตรงเข้า webview ได้
- `src/overlayHitTest.ts` เป็น pure helper สำหรับหา hovered sector จาก deadzone + direction
- frontend ฟัง event `overlay-pointer-move` จาก Rust global hook เป็น fallback สำหรับ transparent WebView
- CSS visual ใช้ `.radial-item.is-hovered` และ `.radial-item.selected`
- Rust backend apply payload ได้ 2 ทาง: emit Tauri event และ `window.eval(...)` เรียก `window.__orbitApplyOverlayPayload(...)` โดยตรง เผื่อ event delivery ตอน window hidden/เพิ่ง show ยังไม่เสถียร

ข้อสังเกต:

- ภาพที่ผู้ใช้ส่งมาแสดงว่า overlay ยังค้าง visible กลางจอจริง
- เพราะฉะนั้น bug อยู่ที่ overlay lifecycle จริง ไม่ใช่แค่ visual glitch
- อีก incident หนึ่งที่เจอจริงคือ overlay window เปิดเป็นหน้า error ของ `127.0.0.1` เพราะ Tauri window routing ชี้ผิดหน้า ทำให้ดูเหมือน overlay ใช้งานไม่ได้ทั้งระบบ

## 10. Action runner

อยู่ที่ `src-tauri/src/runner.rs`

รองรับ

- open URL
- open app
- open folder
- hotkey
- paste text

ข้อสังเกต:

- ปัจจุบัน action execution ไม่ควรทำให้ overlay ค้างก่อน execute
- แต่ถ้า hotkey/paste inject input แปลก ๆ อาจมี side effect ระหว่างหลัง execute
- สำหรับ root cause overlay sticking, runner ยังไม่ใช่ suspect อันดับต้น

## 11. Tray behavior

อยู่ที่ `src-tauri/src/tray.rs`

เมนูหลัก

- open main window
- toggle autostart
- reload config
- open config folder
- quit

quit path:

- `crate::hook::stop_hook()`
- `app.exit(0)`

ข้อสังเกต:

- quit path นี้เป็น cleanup path เดียวที่ exit app จริง
- **ปุ่ม X ของ main window ตอนนี้ = hide-to-tray** ไม่ใช่ `exit(0)` (ดู section 5)
- ดังนั้นทางเดียวที่ปิด app สนิทคือ tray → Quit Orbit
- tray "Reload config" apply trigger config เข้า hook ก่อน update state เสมอ (ไม่ลืม `apply_trigger_config`)

## 12. Logging / diagnostics status

`src-tauri/src/logging.rs` setup tracing ไป stdout + file

ปัญหาที่พบจริง

- `orbit.log` ถูกสร้างแต่ length = `0`
- runtime trace ถูกแยกไป `orbit-runtime-trace.log` แล้ว

hypothesis:

- file handle ของ tracing layer อาจชนกับการ append ถ้าใช้ไฟล์เดียวกัน
- หรือ process ที่ผู้ใช้เจอจริงเป็น instance เก่าที่ไม่ได้ include code ล่าสุด
- หรือ session ปัจจุบันมี stale processes มากจนการทดสอบ build ใหม่ไม่ clean

ข้อแนะนำ:

- ถ้าจะเก็บ runtime trace ต่อ ให้ใช้ไฟล์แยกจาก `orbit.log`
- เช่น `orbit-runtime-trace.log`

## 13. อาการที่ผู้ใช้ report จริง

จากหลายรอบของการทดสอบ

- เปิดโปรแกรมแล้ว overlay หรือ behavior ไม่ตรงคาด
- คลิกซ้าย/ขวาหลังใช้งานเพี้ยน
- right-click context menu เคยเด้งบน overlay
- overlay ค้างกลางจอ
- หน้าจอรู้สึกกระตุก
- เปิด exe ใหม่แล้วเหมือนยังเจอตัวเก่าค้าง

ภาพล่าสุดยืนยัน:

- overlay ยัง visible กลางจอจริง
- ไม่ใช่แค่การ highlight selection ค้าง
- ไม่ใช่แค่ context menu bug แล้ว

## 14. Root-cause candidates ที่มีน้ำหนักสูง

### Candidate A: multi-instance / multi-hook contamination

น้ำหนัก: สูงมาก

เหตุผล

- เห็นหลาย `Orbit.exe` พร้อมกัน
- เห็นหลาย `tauri-app.exe` พร้อมกัน
- session เก่ามีประวัติ close-to-tray สะสม state
- single-instance path ยังไม่น่าเชื่อถือแม้เปลี่ยนเป็น file lock แล้ว เพราะ runtime proof ยังไม่ผ่าน

ผลที่เป็นไปได้

- แต่ละ instance มี hook ของตัวเอง
- instance หนึ่ง show overlay
- อีก instance ไม่ได้รับ release/cancel path เดียวกัน
- ผลรวมคือ overlay ค้างและ input เพี้ยน

### Candidate B: overlay hide path ไม่ deterministic

น้ำหนัก: กลาง

เหตุผล

- overlay hide เคยพึ่ง `run_on_main_thread`
- ตอนนี้แม้สั่ง hide แล้ว ผู้ใช้ยังเห็น overlay
- อาจมี race ระหว่าง state loop, window lookup, visibility, และ stale instance

### Candidate C: runtime config / state drift

น้ำหนัก: ต่ำถึงกลาง

เหตุผล

- config file เป็น mutable runtime state
- ถ้า parse fail ระบบจะ fallback default
- ณ สภาพโค้ดปัจจุบัน field action ใช้ `value` ตรงกันแล้ว แต่ยังต้องเช็ก file content จริงทุกครั้ง

### Candidate D: logging / debug blindness

น้ำหนัก: สูงในเชิง workflow

เหตุผล

- ไม่มี reliable runtime evidence จากไฟล์ log
- ทำให้หลายรอบที่ผ่านมาแก้อาศัย symptom มากกว่า trace จริง

## 15. จุดที่ “ไม่ควรเดา”

คนใหม่ที่มารับช่วงงานนี้ไม่ควร assume เรื่องต่อไปนี้โดยไม่มีหลักฐาน

- app ที่ผู้ใช้เปิดอยู่คือ build ล่าสุด
- มี Orbit instance แค่ตัวเดียว
- `orbit.log` สะท้อนพฤติกรรมของ instance ที่ผู้ใช้กำลังเห็น
- config ใน AppData ถูก parse สำเร็จ
- overlay ที่เห็นอยู่มาจาก process ล่าสุด

## 16. แผนแนะนำสำหรับการแก้ root cause ต่อ

ลำดับที่ควรทำ

1. แยก trace file ใหม่ออกจาก `orbit.log`
   - ปัจจุบันแยกเป็น `orbit-runtime-trace.log` แล้ว
2. ทำ single-instance ให้ deterministic
   - พึ่งกลไกเดียว ไม่ใช้หลายชั้นที่ซ้อนกันแล้ว debug ยาก
   - ตอน startup เขียน trace ว่าเข้า guard path ไหน
3. ทำ close behavior ให้สะสม state น้อยที่สุด
   - ปัจจุบัน X = hide-to-tray; exit สนิทผ่าน tray Quit เท่านั้น
   - stale instance พึ่ง `cleanup_stale_instances()` + lock
4. ตอน startup:
   - reset hook capture
   - force hide overlay
   - trace startup instance id / pid / current exe path
5. ตอน show/hide overlay:
   - trace pid, command, window existence, result
6. ถ้ายังมี stuck overlay:
   - enumerate current Orbit windows/processes ต่อ pid

## 17. Incident 2026-06-24 ที่แก้จบแล้ว

อาการที่เจอจริง

- ผู้ใช้กดซ้าย+ขวาแล้วเหมือนค้าง
- ไม่มี radial overlay ให้ใช้งาน
- บางรอบมีหน้าต่าง error `127.0.0.1` โผล่แทน overlay
- บางรอบ trace แสดงว่า overlay ถูก `show` แล้ว แต่หายทันทีจนผู้ใช้มองไม่เห็น

root cause ที่ยืนยันแล้ว

1. ทดสอบคนละ binary
   - ตัวที่ผู้ใช้เปิดอยู่เคยเป็น build เก่าใน `D:/Orbit/src-tauri/target/release/Orbit.exe`
   - ขณะเดียวกันมีรอบที่ build ใหม่ออกไปอีก target path หนึ่ง
   - ผลคือแก้แล้วแต่ผู้ใช้ยังเห็นอาการเดิม

2. Tauri overlay window route ผิด
   - `src-tauri/tauri.conf.json` เคยทำให้ overlay ไปหน้าไม่ถูกต้อง
   - ผลคือ overlay กลายเป็นหน้า browser error ของ `127.0.0.1`

3. low-level hook install ไม่ deterministic
   - `src-tauri/src/hook.rs` เคยส่ง `HINSTANCE(null)` เข้า `SetWindowsHookExW`
   - แก้เป็นใช้ `GetModuleHandleW(None)` และเขียน trace `hook.install.ok`

4. trigger loop reconcile ปุ่มจากแหล่งข้อมูลผิด
   - `src-tauri/src/trigger_loop.rs` เคยใช้ `GetAsyncKeyState`
   - ตอน hook block chord/overlay อยู่ ค่า key state ที่อ่านกลับมาอาจบอกว่า "ปล่อยปุ่มแล้ว" ทั้งที่ hook state ยังถือว่ากดอยู่
   - ผลคือเกิด `ShowOverlay` แล้วตามด้วย `Cancel` ภายในไม่กี่ ms
   - นี่คือ root cause หลักของอาการ "กดแล้วไม่เกิดอะไรขึ้น"

5. state machine เคยถูกแก้ให้เปิด overlay ทันทีจาก second click
   - behavior นี้ทำให้การ debug สับสนและไม่ตรงกับ `plan.md`
   - สุดท้ายคืน flow ให้กลับไปใช้ `hold_ms` ตามเดิม

ไฟล์ที่แก้จริงในรอบนี้

- `D:/Orbit/src-tauri/tauri.conf.json`
- `D:/Orbit/src-tauri/src/hook.rs`
- `D:/Orbit/src-tauri/src/trigger_loop.rs`
- `D:/Orbit/src-tauri/src/input/trigger_state.rs`
- `D:/Orbit/.cargo/config.toml`

validation ที่ใช้ปิดงาน

- `cargo test --target-dir D:/Orbit/src-tauri/target`
- `cargo check --target-dir D:/Orbit/src-tauri/target`
- `npm run tauri build`
- เปิด `D:/Orbit/src-tauri/target/release/Orbit.exe` แล้วผู้ใช้ยืนยันว่าใช้งานได้แล้ว

## 18. จุดที่ควรแก้ก่อนเป็นอันดับแรก

### App-specific profiles 2026-06-26 (schema เปลี่ยนแบบ additive)

- schema: เพิ่ม `AppConfig.profiles: Vec<AppProfile>` ใช้ `#[serde(default)]` → config เก่าที่ไม่มี field นี้ load ได้ profiles ว่าง (backward compatible 100%); `AppProfile { name, match_apps, actions }`
- runtime: `AppConfig::resolve_actions(foreground_exe)` (pure, testable) เลือก profile แรกที่ `match_apps` ตรง foreground exe (case-insensitive) ไม่ตรงใช้ global actions; `trigger_loop.rs` resolve ตอน `ShowOverlay` (reuse exe จาก disabled-app check) แล้วใช้ action set เดียวกันตลอด show→update→execute; overlay geometry (items/radius) ยังเป็น global
- validate: profile name ห้ามว่าง (`EmptyProfileName`); action ใน profile ใช้ validation เดียวกับ global (refactor เป็น `validate_action()`)
- UI: Actions tab เพิ่ม dropdown เลือก action set (Default / แต่ละ profile); Profiles tab เพิ่ม CRUD (ชื่อ + match apps), edit actions ผ่าน Actions tab
- **running-apps picker** (2026-06-26): `apps.rs` + command `list_running_apps` (read-only, EnumWindows → แอปที่มี visible window, dedup ตาม exe, คืน `{exe,title}`); ใน profile modal ปุ่ม "Browse running apps" เปิด picker ค้นหาได้ เลือกแล้วเติม exe ให้อัตโนมัติ — ผู้ใช้ไม่ต้องรู้ชื่อ .exe เอง; pure helper `file_name_of` มี unit test
- tests: resolve (5), migration (legacy ไม่มี profiles → ว่าง / preserve เมื่อมี), validate profile (3) → `cargo test --lib` 75 passed, clippy clean, frontend build + 4 suites ผ่าน
- **behavior preservation**: ถ้าไม่มี profile = พฤติกรรมเดิมเป๊ะ (resolve_actions คืน global actions)

### Features pass 2026-06-26 (เพิ่มฟีเจอร์ใหม่ 4 ตัว, มี test กำกับ)

1. **Pause/Resume hook** — `hook.rs` เพิ่ม `HOOK_ENABLED` atomic + `set_hook_enabled/is_hook_enabled/toggle_hook_enabled`; `mouse_proc`/`keyboard_proc` ถ้า disabled จะ pass-through ทุก event (ไม่ trigger ไม่ block) และ reset capture ตอน pause; tray เพิ่มเมนู check "Enabled"; `SystemStatus.hook_enabled` ใหม่ + dashboard แสดงสถานะ "Paused" (amber)
2. **Log rotation / size cap** — `app.rs` เพิ่ม `rotate_if_too_large()` ; trace file cap 2MB rotate เป็น `orbit-runtime-trace.1.log`; `logging.rs` rotate `orbit.log` เป็น `orbit.log.old` ตอน startup ถ้าเกิน 5MB (กันไฟล์โตไม่จำกัด)
3. **Clipboard restore หลัง paste_text** — `runner.rs` เก็บ text เดิมก่อนเขียนทับ แล้วคืนค่าหลัง 400ms ใน thread แยก (best-effort, ไม่ log ค่า clipboard)
4. **Export / Import config** — `settings.html`/`settings.ts` เพิ่มปุ่ม Export (Blob download) / Import (file input → `save_config` ที่ backend validate ให้) ไม่เพิ่ม dependency ใหม่

verification: `cargo test --lib` 66 passed, `cargo clippy --all-targets` clean, `npm run build` + 4 frontend suites ผ่าน, `npx tauri build` สำเร็จ และเปิด exe ใหม่ยืนยัน startup log ครบ

### Stabilization pass 2026-06-26 (behavior-preserving, แก้แล้ว)

ทำตาม spec `.kiro/specs/orbit-stabilization` โดยไม่เปลี่ยนพฤติกรรมเดิม:

- diagnostics: เพิ่ม `info!("Orbit startup complete")` + trace `run.startup.complete` (แก้อาการ `orbit.log` ว่าง), trace `overlay.startup.hidden`, และ `hook.activation.start`/`hook.activation.end`
- **logging root cause (สำคัญ)**: `orbit.log` ว่าง/ไม่มี INFO เพราะ env var `RUST_LOG=warn` ตั้งไว้ระดับ User/Machine ทำให้ `EnvFilter::try_from_default_env()` กรอง info ออกจากทั้ง stdout และ file layer แก้โดยให้ file layer ใน `logging.rs` ใช้ filter คงที่ (`info,orbit=debug,orbit_app_lib=debug`) แยกจาก RUST_LOG ส่วน console layer ยังเคารพ RUST_LOG เหมือนเดิม → `orbit.log` เชื่อถือได้แล้ว ยืนยันด้วย runtime: log วันที่ 2026-06-26 มี startup→config→hooks→startup complete→trigger ครบ
- instance guard: pure `format_guard_trace` (decision/pid/exe) ใน `acquire_single_instance_guard`, pure `is_stale_orbit_path`, และ summary trace `cleanup.done killed=N scanned=M`
- ลบ dead code `calculate_item_hit_direction` (+ helper `direction_angle_degrees`/`ordered_directions` + 3 tests) ออกจาก `direction.rs`
- เพิ่ม proptest (dev-dependency) + property/regression tests ล็อกพฤติกรรม: trigger_state (hold/release/deadzone/timeout), direction sector equivalence, config round-trip, guard trace, stale-path predicate, autostart, unknown-field tolerance, action-type enumeration
- gate ผ่านครบ: `cargo test --lib` 64 passed, `cargo clippy --all-targets` clean, 4 frontend suites ผ่าน

ยังไม่ทำ (กันเสี่ยงเปลี่ยนพฤติกรรม / รอตัดสินใจ):

- **`mouse_proc` → `decide_mouse_event` extraction (Task 4)**: เลื่อนออกไป เพราะเป็น refactor เสี่ยงสุดบนฟังก์ชันวิกฤตที่ verify runtime Win32 hook ในที่นี้ไม่ได้ ควรทำพร้อม test บนเครื่องจริง
- **Req 3.6 (ไม่เขียนทับ config.json บนดิสก์ตอน validate fail)**: ต้องให้ผู้ใช้ตัดสินใจก่อน ตอนนี้คงพฤติกรรมเดิม (rewrite default ลงดิสก์)
- regression tests ที่ผูกกับ Tauri/Win32 (trigger_loop hide-before-execute, overlay startup-hidden runtime) ทำในรอบ on-device; privacy ตอนนี้คุมด้วย frontend `test:hygiene` ที่ผ่านอยู่

## 18b. จุดที่ควรแก้ก่อนเป็นอันดับแรก (เดิม)

ถ้าต้องเลือก “root cause” ที่มี payoff สูงสุดก่อน:

1. single-instance / close-to-tray lifecycle
2. trace file ที่เชื่อถือได้
3. overlay hide/show path ที่ deterministic

เหตุผล:

- ถ้า instance lifecycle ยังมั่ว ทุกการ debug ของ overlay จะปนกับ process เก่า
- ถ้าไม่มี trace file จริง ทุก fix จะยังเดาอยู่
- ถ้า overlay teardown ยังไม่ deterministic ต่อให้มี instance เดียวก็ยังค้างได้

## 18. Checklist สำหรับคนใหม่ก่อนเริ่ม debug

ก่อนแตะโค้ด

1. อ่าน `plan.md`
2. อ่านไฟล์นี้ทั้งไฟล์
3. ตรวจว่าเครื่องมี Orbit กี่ process
4. ตรวจว่า `config.json` ใช้ field action เป็น `value`
5. ตรวจว่า log file ที่ใช้ debug เขียนได้จริงหรือไม่

ก่อนทดสอบ runtime

1. ปิด `tauri dev` instance ทั้งหมด
2. ปิด `Orbit.exe` instance ทั้งหมด
3. เปิด release exe แค่ตัวเดียว
4. บันทึก pid ของ process ที่เพิ่งเปิด
5. ดู trace/log ของ pid เดียวกัน

ก่อนสรุปว่า fix ใช้ได้

1. trigger overlay ได้
2. ลากเลือก direction ได้
3. ปล่อยปุ่มแล้ว overlay หาย
4. ไม่มี overlay ค้างกลางจอ
5. ไม่มี right-click menu โผล่
6. ไม่มีอาการคลิกซ้าย/ขวาเพี้ยนหลังจบ interaction
7. เปิด exe ซ้ำแล้วไม่เกิด instance เพิ่ม

## 19. สรุปสั้นที่สุด

โปรเจคนี้ไม่ได้มีบัคเดียว

มันมีอย่างน้อย 4 ชั้นที่ชนกัน

1. lifecycle ของหลาย process / tray / startup
2. low-level mouse hook capture
3. trigger state machine กับ overlay orchestration
4. config + logging drift

ดังนั้นถ้าจะ “แก้ root cause จริง” ต้องเริ่มจากทำให้ runtime มี instance เดียว, trace เชื่อถือได้, schema ตรงกัน ก่อน แล้วค่อยวินิจฉัย overlay lifecycle ต่อใน environment ที่สะอาด

## 20. File-by-file developer guide

ส่วนนี้คือแผนที่ไฟล์สำหรับ dev คนใหม่ ให้อ่านคู่กับ `plan.md` และใช้เป็นจุดเริ่มก่อนแก้โค้ด

### Root files

- `README.md`
  - ยังเป็น Tauri template สั้น ๆ ไม่ใช่เอกสารระบบจริง
  - อย่าใช้เป็น source of truth สำหรับ behavior ของ Orbit
  - ถ้าจะทำ README ใหม่ ให้ย้ายข้อมูลที่สรุปแล้วจาก `context.md` ไปเขียนใหม่อย่างเป็นระเบียบ

- `context.md`
  - เอกสาร onboarding/debug หลักของโปรเจค
  - อธิบาย architecture, build path ที่ถูกต้อง, runtime paths, known pitfalls, และแผนที่ไฟล์
  - ต้องอัปเดตทุกครั้งที่เปลี่ยน trigger lifecycle, build flow, config schema, หรือ path artifact

- `plan.md`
  - product/engineering plan เดิมของ Orbit
  - ใช้ดู intent ระดับระบบ เช่น radial menu flow, reliability priority, overlay behavior
  - ถ้า implementation ขัดกับ `plan.md` ให้ตรวจว่าเป็น deliberate change หรือ regression

- `package.json`
  - กำหนด frontend scripts และ Tauri CLI entry
  - script สำคัญ:
    - `npm run build` = TypeScript compile + Vite build ไป `D:/Orbit/dist`
    - `npm run tauri` = เรียก Tauri CLI
  - สำหรับ app ใช้งานจริง ให้ใช้ `npx tauri build` หรือ `npm run tauri -- build` ไม่ใช่ `cargo build --release` อย่างเดียว

- `package-lock.json`
  - lock dependency ฝั่ง Node/Vite/Tauri CLI
  - ถ้า dependency เปลี่ยนต้อง commit คู่กับ `package.json`

- `tsconfig.json`
  - TypeScript config สำหรับ frontend
  - เปิด strict/no-unused บางส่วน ดังนั้นตัวแปรที่ไม่ได้ใช้จะทำให้ `npm run build` fail

- `vite.config.ts`
  - Vite config สำหรับ dev server/build
  - dev server ใช้กับ Tauri dev เท่านั้น
  - production assets ถูกเขียนไป `D:/Orbit/dist` แล้ว Tauri bundle ผ่าน `frontendDist`

- `.gitignore`
  - ignore build artifacts เช่น `dist`, `target`, local/runtime noise
  - อย่าแก้เพื่อ commit binary/generated artifacts เว้นแต่ผู้ใช้ขอชัดเจน

### Frontend shell files

- `index.html`
  - HTML/CSS ของ overlay radial menu
  - โหลด `/src/main.ts`
  - CSS หลักของ overlay อยู่ในไฟล์นี้ ไม่ได้ใช้ `src/styles.css`
  - class สำคัญ:
    - `.menu-orb` = พื้น radial menu
    - `.center-orb` = ปุ่มกลาง
    - `.radial-item` = item รอบวง
    - `.radial-item.is-hovered` = circular elevated hover highlight จาก manual hit-test
    - `.radial-item.selected` = state ที่ backend ส่งมาตอนลากเลือก
  - อย่าแก้ hover bug ด้วย CSS `:hover`; transparent/layered overlay บน Windows unreliable
  - DOM elements ตั้ง `pointer-events: none` เพื่อไม่พึ่ง transparent pixel hit-testing

- `settings.html`
  - HTML/CSS ของ main settings window
  - โหลด `/src/settings.ts`
  - ใช้ Tailwind CDN และ Material Symbols
  - page หลัก:
    - `page-dashboard`
    - `page-actions`
    - `page-profiles`
    - `page-settings`
  - section สำคัญใน Settings:
    - `Activation Trigger`
    - overlay item count
    - radius
    - show labels
  - ถ้าเพิ่ม input ใหม่ ต้องเพิ่ม id ใน HTML และ wire ใน `src/settings.ts`

### Frontend TypeScript

- `src/main.ts`
  - logic ของ overlay window
  - รับ payload จาก backend event `overlay-update`
  - รับ payload direct-apply ผ่าน `window.__orbitApplyOverlayPayload(...)`
  - รับ coordinate fallback จาก backend event `overlay-pointer-move`
  - function สำคัญ:
    - `bootstrapMenu()` โหลด config ครั้งแรกผ่าน `invoke("get_config")`
    - `buildPayloadFromConfig()` สร้าง overlay payload fallback ฝั่ง frontend
    - `renderItems()` ลบ `.radial-item` เดิมทั้งหมดแล้ว build ใหม่จาก payload ปัจจุบัน
    - `updateHover()` คำนวณ hovered item จาก mouse position แบบ sector โดยใช้ `deadzone_px`
    - `setHoveredItem()` sync `.is-hovered` และ clear stale state
    - `setSelectedItem()` sync `.selected` จาก backend `selected`
  - frontend ใช้ `payload.radius_px` จริงในการวาง item; fallback เป็น `RADIUS_8`/`RADIUS_4` เฉพาะเมื่อ payload ไม่มีค่า
  - frontend ใช้ `payload.deadzone_px` จริงในการคำนวณ hover sector
  - empty action slots ไม่ถูกสร้างเป็น `.radial-item` และไม่เข้า `hitItems`
  - ถ้า backend มี `selected` อยู่ local pointer hover ต้องไม่ override visual state นั้น
  - ถ้าเพิ่ม action type ใหม่ ต้องเพิ่ม icon mapping ในไฟล์นี้ด้วย

- `src/overlayHitTest.ts`
  - pure helper สำหรับ manual hover detection
  - `findHoveredRadialSector(mouseX, mouseY, items, { centerX, centerY, deadzonePx, itemCount })` return direction id หรือ null
  - ignore item ที่ `action=false`
  - return `null` ถ้าเมาส์ยังอยู่ใน deadzone หรือ direction นั้นไม่มี action
  - มี regression test ใน `tests/overlayHitTest.test.mjs`

- `src/settings.ts`
  - logic ของ settings UI ทั้งหมด
  - โหลด config ผ่าน `invoke<AppConfig>("get_config")`
  - save ผ่าน `invoke("save_config", { newConfig: config })`
  - function สำคัญ:
    - `renderGrid()` render action grid 3x3
    - `renderActivationSettings()` sync UI ของ Activation Trigger
    - `applyActivationFormToConfig()` เขียนค่า trigger UI กลับเข้า config
    - `validateShortcut()` validation ฝั่ง UI ก่อน save
    - `shortcutFromKeyboardEvent()` record shortcut จาก key event
    - `saveConfig()` เรียก Tauri command แล้ว backend จะ update runtime state ทันที
  - ถ้าแก้ config schema ต้องแก้ TypeScript interface ในไฟล์นี้ให้ตรงกับ Rust model

- `src/styles.css`
  - legacy CSS จาก prototype เก่า
  - overlay ปัจจุบันไม่ได้พึ่งไฟล์นี้เป็นหลัก เพราะ `index.html` มี CSS inline
  - อย่าแก้ไฟล์นี้เพื่อแก้ overlay UI เว้นแต่ย้าย CSS architecture ใหม่

- `src/assets/*.svg`
  - asset จาก Vite/Tauri template
  - ปัจจุบันไม่ใช่ core UI asset ของ Orbit

### Tauri config and build files

- `src-tauri/tauri.conf.json`
  - Tauri config หลัก
  - `build.devUrl = http://127.0.0.1:1420` ใช้เฉพาะ dev mode
  - `build.frontendDist = ../dist` คือ production assets path
  - `app.windows[main]` โหลด `/settings.html`
  - `app.windows[overlay]` โหลด `/index.html`
  - `bundle.icon` ใช้ icon files ใน `src-tauri/icons`
  - Windows ใช้ `icons/icon.ico` เป็น icon หลัก
  - ถ้าเห็น app เปิดเป็น `ERR_CONNECTION_REFUSED 127.0.0.1` แปลว่าเปิด binary ที่ไม่ได้ผ่าน Tauri production bundle หรือเปิด dev artifact ผิดตัว

- `src-tauri/Cargo.toml`
  - Rust package/dependencies
  - dependencies หลัก:
    - `tauri` window/runtime/tray
    - `windows` Win32 hooks/window styles
    - `enigo` hotkey/paste simulation
    - `arboard` clipboard
    - `directories` app data path
    - `tracing`/`tracing-appender` logging
    - `fs2` instance lock
  - ถ้าเพิ่ม Win32 API ใหม่ ต้องเพิ่ม feature ใน dependency `windows`

- `src-tauri/Cargo.lock`
  - lock dependency ฝั่ง Rust
  - เปลี่ยนเมื่อ `Cargo.toml` เปลี่ยนหรือ cargo update

- `src-tauri/build.rs`
  - Tauri build script
  - ปกติไม่ต้องแก้

- `src-tauri/installer-hooks.nsh`
  - NSIS installer hooks
  - ใช้ตอน `npx tauri build` สร้าง `bundle/nsis`

### Rust entry and app lifecycle

- `src-tauri/src/main.rs`
  - binary entry point
  - เรียก `orbit_app_lib::run()`
  - ไม่ควรใส่ business logic ในไฟล์นี้

- `src-tauri/src/lib.rs`
  - app bootstrap หลัก
  - declare modules ทั้งหมด
  - setup logging
  - cleanup stale Orbit instances
  - acquire single-instance lock
  - load config
  - apply trigger config เข้า hook runtime
  - create tray
  - setup overlay
  - start trigger loop
  - register Tauri commands
  - handle close main window
  - จุดเสี่ยง:
    - `cleanup_stale_instances()` terminate process ที่ path ตรงกับ exe ปัจจุบัน/debug exe
    - single-instance lock ต้องทำงานก่อนเริ่ม hook
    - close behavior ตอนนี้ hide-to-tray; exit จริงผ่าน tray Quit เท่านั้น
    - autostart: เปิดด้วย `--orbit-autostart` จะ start แบบ hidden (ไม่ show main window)

- `src-tauri/src/app.rs`
  - path helper สำหรับ app data
  - function สำคัญ:
    - `get_orbit_dir()`
    - `get_config_path()`
    - `get_log_path()`
    - `get_runtime_trace_path()`
    - `get_instance_lock_path()`
    - `append_runtime_trace()`
  - runtime files อยู่ใต้ `C:/Users/<user>/AppData/Roaming/Orbit`
  - ถ้าต้อง debug runtime จริง ให้ดู trace file จากไฟล์นี้

- `src-tauri/src/logging.rs`
  - setup tracing subscriber
  - เขียน log ไป app data log path
  - ถ้า `orbit.log` ว่าง ให้ใช้ `append_runtime_trace()` ประกอบ เพราะ trace helper เขียนตรงกว่า

- `src-tauri/src/tray.rs`
  - system tray icon/menu
  - โหลด tray icon จาก `src-tauri/icons/tray-icon.png`
  - menu:
    - Open Orbit
    - Start with Windows
    - Reload config
    - Open config folder
    - Quit Orbit
  - ถ้าแก้ reload config ต้องอย่าลืม apply runtime hook config ด้วย ไม่ใช่แค่เปลี่ยน state ใน memory

### Config system

- `src-tauri/src/config/mod.rs`
  - module exports ของ config
  - re-export `load_or_create_config` และ model types

- `src-tauri/src/config/model.rs`
  - schema ของ `config.json`
  - struct หลัก:
    - `AppConfig`
    - `TriggerConfig`
    - `OverlayConfig`
    - `ActionConfig`
  - activation schema:
    - `activation_trigger_type`
    - `activation_shortcut`
    - `activation_mouse_combo`
    - `activation_modifier_mouse`
  - `OverlayConfig.animation_speed` default เป็น `"fast"` ตอน deserialize ถ้า config เก่าไม่มี field
  - `OverlayConfig.hover_effects` default เป็น `true` ตอน deserialize ถ้า config เก่าไม่มี field
  - ถ้าเปลี่ยน field ในไฟล์นี้ ต้องแก้:
    - `defaults.rs`
    - `validate.rs`
    - `src/settings.ts`
    - migration/loading behavior ใน `loader.rs` ถ้า config เก่าต้องยังใช้ได้

- `src-tauri/src/config/defaults.rs`
  - default config ที่สร้างเมื่อไม่มี config หรือ config เสีย
  - default activation ตอนนี้:
    - `mouse_combo`
    - `left_right_click`
    - shortcut fallback `ctrl+space`
    - modifier mouse fallback `ctrl + right_click`
  - default actions:
    - Up = ChatGPT URL
    - Right = Copy hotkey
    - Down = Email paste text
    - Left = Terminal app

- `src-tauri/src/config/loader.rs`
  - load/create config จาก disk
  - ถ้า config parse ไม่ได้หรือ validate ไม่ผ่าน จะ rewrite default config
  - จุดสำคัญ: นี่ทำให้ user config หายได้ถ้า schema ใหม่ไม่ backward-compatible
  - ถ้าจะเปลี่ยน schema จริง ควรเพิ่ม migration แทน rewrite default ทันที
  - regression สำคัญ: `preserves_user_actions_when_migrating_missing_overlay_fields` ต้องผ่าน เพื่อพิสูจน์ว่า legacy config ที่ `actions: {}` ไม่ถูกเติม default actions กลับมา

- `src-tauri/src/config/validate.rs`
  - validation ฝั่ง backend ก่อน save/load
  - เช็ค schema version, hold ms, deadzone, radius, item count, action label/value
  - validation shortcut:
    - ห้าม empty
    - ต้องมี modifier
    - ห้าม reserved combo เช่น `ctrl+alt+delete`
    - ห้าม `win`/`meta`
    - main key ต้อง supported
  - ถ้า UI validation ต่างจาก backend จะเกิด save fail จาก Tauri command

### Input and trigger runtime

- `src-tauri/src/input/mod.rs`
  - re-export input modules

- `src-tauri/src/input/mouse_event.rs`
  - types ของ mouse event ที่ส่งจาก hook เข้า trigger loop
  - `MouseButton`: Left, Right, Middle, X1, X2
  - `MouseEventKind`: ButtonDown, ButtonUp, Move, Wheel
  - `MouseEvent`: kind, x, y, timestamp, injected

- `src-tauri/src/input/direction.rs`
  - คำนวณ direction จาก dx/dy
  - รองรับ 4 items และ 8 items
  - ใช้ screen coordinate ที่ y ลงล่าง
  - `calculate_direction()` คือ logic ปัจจุบันของ radial sector selection
  - `calculate_item_hit_direction()` เป็น dead code (ยังมี test แต่ไม่มี caller จริง) — item center / item hit radius ไม่ใช่ source of truth ของ selection แล้ว
  - ถ้า selection ทิศทางผิด ให้เริ่ม debug ที่ไฟล์นี้กับ quadrant math, item count, และ active action directions

- `src-tauri/src/input/trigger_state.rs`
  - state machine ของ overlay interaction
  - state:
    - `Idle`
    - `Pending`
    - `OverlayVisible`
  - command:
    - `None`
    - `ShowOverlay`
    - `UpdateSelection`
    - `Execute`
    - `Cancel`
  - API สำคัญ:
    - `start_activation(origin, timestamp_ms)`
    - `end_activation()`
    - `handle_event(mouse_event)`
    - `tick(current_time_ms)`
    - `update_config(hold_ms, deadzone_px, items, radius_px, active_directions)`
  - ไฟล์นี้ไม่รู้เรื่อง Win32/global hook; มันรับ event เชิง domain จาก `hook.rs`/`trigger_loop.rs`
  - `handle_event()` เลือก action ด้วย `calculate_direction(dx, dy, items)` หลังพ้น deadzone แล้ว filter ด้วย configured active directions
  - `radius_px` ยังอยู่ใน config/update path เพื่อ sync payload/visual layout แต่ไม่ใช่เงื่อนไข execute
  - `end_activation()` execute เมื่อ `selected` เป็น direction ที่ active อยู่จริง ไม่ต้อง hit วง item
  - regression สำคัญ: `empty_action_slot_is_not_selected_or_executed`
  - regression เพิ่ม: `drag_past_deadzone_selects_direction_without_exact_item_hit`

- `src-tauri/src/hook.rs`
  - global low-level input hook
  - ติดตั้งทั้ง mouse hook และ keyboard hook
  - แปลง raw Win32 events เป็น `HookEvent`
  - รองรับ Activation Trigger:
    - Mouse combo
    - Keyboard shortcut
    - Modifier + Mouse
  - runtime config ถูก set ผ่าน `apply_trigger_config(&AppConfig)`
  - ใช้ atomic state:
    - `OVERLAY_ACTIVE`
    - `ACTIVATION_ACTIVE`
  - function สำคัญ:
    - `start_mouse_hook(sender)`
    - `stop_hook()`
    - `set_overlay_active(active)`
    - `clear_trigger_capture()`
    - `apply_trigger_config(config)`
  - ถ้า trigger ใหม่ไม่ทำงาน ให้ดูไฟล์นี้ก่อน `trigger_state.rs`
  - ระวังมากกับการ block input: return `LRESULT(1)` จะกลืน input ไม่ส่งต่อให้ Windows/app อื่น

- `src-tauri/src/trigger_loop.rs`
  - bridge ระหว่าง hook, state machine, overlay, runner
  - สร้าง channel แล้ว start hook
  - loop ทุก ~16ms
  - sync config ล่าสุดจาก Tauri state ทุก tick
  - handle `HookEvent`:
    - Mouse move -> emit `overlay-pointer-move` ให้ frontend แล้วค่อย `state_machine.handle_event`
    - Mouse อื่น -> `state_machine.handle_event`
    - ActivationStart -> `state_machine.start_activation`
    - ActivationEnd -> `state_machine.end_activation`
  - command handling:
    - `ShowOverlay` -> เช็ค disabled app แล้ว show overlay
    - `UpdateSelection` -> emit overlay update
    - `Execute` -> hide overlay แล้วเรียก runner
    - `Cancel` -> hide overlay
  - ถ้า overlay ไม่โผล่/ไม่หาย/execute ผิด ให้ดูไฟล์นี้ประกอบ trace
  - `active_action_directions(config)` ส่งเฉพาะ direction ที่มี action เข้า state machine

### Overlay and action execution

- `src-tauri/src/overlay.rs`
  - ควบคุม overlay WebviewWindow
  - `setup_overlay()`:
    - set focusable false
    - set click-through true ตอนยังไม่แสดง
    - apply Win32 extended styles
  - `show_overlay()`:
    - set position รอบ cursor
    - show window
    - apply payload หลัง `window.show()` เพื่อไม่ให้ webview พลาด payload ตอนยัง hidden
    - ส่ง payload ทั้งผ่าน `overlay-update` และ direct `window.eval("window.__orbitApplyOverlayPayload(...)")`
    - set `set_ignore_cursor_events(false)` เพื่อให้ overlay รับ event เท่าที่ Windows/WebView ส่งให้ได้ แต่ hover ไม่พึ่ง DOM event เป็น source หลัก
  - `emit_pointer_move()`:
    - แปลง screen coordinate จาก global hook เป็น coordinate ภายใน overlay 440x440
    - emit `overlay-pointer-move` ไป frontend
  - `update_overlay_selection()`:
    - ส่ง selected direction ไป frontend ทั้ง event และ direct apply
  - payload ที่ส่งมี `deadzone_px`, `radius_px`, `selected`, `action_items`
  - มี runtime trace `overlay.show.payload`, `overlay.selection.payload`, `overlay.reload.payload` เพื่อเทียบ config/directions ที่ backend ส่งจริง
  - `hide_overlay()`:
    - set click-through true
    - hide
    - reposition ไปนอกจอ
  - ถ้า hover ไม่ขึ้น ให้เช็ค `overlay-pointer-move`, `hoverItems`, และ `findHoveredRadialSector()` (ฝั่ง frontend `overlayHitTest.ts`) ก่อน CSS

- `src-tauri/src/runner.rs`
  - execute action หลังผู้ใช้เลือก direction
  - action ที่รองรับ:
    - OpenUrl
    - OpenApp
    - OpenFolder
    - Hotkey
    - PasteText
  - Hotkey/paste ใช้ `enigo`
  - PasteText เขียน clipboard ผ่าน `arboard` แล้วส่ง Ctrl+V
  - ถ้าเพิ่ม action type ใหม่ ต้องแก้:
    - `config/model.rs`
    - `runner.rs`
    - `overlay.rs` icon/action payload
    - `src/main.ts`
    - `src/settings.ts`
    - `settings.html` ถ้ามี UI เพิ่ม

- `src-tauri/src/foreground.rs`
  - หา foreground executable name
  - ใช้กับ disabled apps
  - `is_disabled_app()` match case-insensitive
  - ถ้า overlay suppress ผิดแอป ให้เริ่มจากไฟล์นี้และ `disabled_apps` ใน config

- `src-tauri/src/commands.rs`
  - Tauri command boundary สำหรับ settings UI
  - commands:
    - `get_config`
    - `save_config`
    - `open_config_path`
    - `get_system_status` (hook_active, action_count, activation summary, overlay settings สำหรับ dashboard)
  - `save_config()` validate -> write disk -> update in-memory state -> apply trigger config ทันที
  - `save_config()` emit `overlay-config-reload` ไป overlay window ทันที เพื่อแก้ stale overlay actions หลังลบ/save โดยไม่เปิด overlay ที่ซ่อนอยู่
  - นี่คือเหตุผลที่เปลี่ยน shortcut/action แล้วใช้ได้โดยไม่ restart

### Icons and assets

- `src-tauri/icons/icon.ico`
  - Windows app/exe icon หลัก
  - ใช้ใน `tauri.conf.json` bundle icon
  - ถ้า Task Manager แสดง icon ขาว/ว่าง ให้ regenerate ไฟล์นี้และ rebuild ด้วย `npx tauri build`

- `src-tauri/icons/32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`
  - source PNG sizes สำหรับ Tauri bundle
  - ควรมีพื้นหลังชัดพอสำหรับ dark/light Windows UI

- `src-tauri/icons/tray-icon.png`
  - icon ที่ `tray.rs` embed ด้วย `include_bytes!`
  - ถ้าแก้ไฟล์นี้ต้อง rebuild Rust/Tauri เพราะถูกฝังตอน compile

- `src-tauri/icons/orbit.svg`, `tray.svg`
  - vector source/reference
  - ไม่ได้ถูก embed โดยตรงใน runtime app ยกเว้นเอาไป generate PNG/ICO ใหม่

### Generated/build directories

- `dist/`
  - output จาก `npm run build`
  - Tauri production bundle ใช้ผ่าน `frontendDist = ../dist`
  - ถ้าแก้ frontend แล้วไม่รัน `npm run build` หรือ `npx tauri build` app production จะยังใช้ frontend เก่า

- `src-tauri/target/`
  - Rust/Tauri build output
  - app exe ที่ถูกต้องหลัง Tauri build:
    - `src-tauri/target/release/Orbit.exe`
  - installers:
    - `src-tauri/target/release/bundle/nsis/Orbit_0.1.0_x64-setup.exe`
    - `src-tauri/target/release/bundle/msi/Orbit_0.1.0_x64_en-US.msi`
  - ห้ามถือไฟล์ debug/old process เป็นตัวทดสอบผลล่าสุด

## 21. Correct build and launch checklist

ทุกครั้งที่ต้องส่ง app ให้ user ทดสอบ:

1. ปิด process เก่า:
   - `Get-Process Orbit,orbit -ErrorAction SilentlyContinue | Stop-Process -Force`
2. ตรวจ build เร็ว:
   - `cargo check` จาก `D:/Orbit/src-tauri`
   - `npm run build` จาก `D:/Orbit`
3. build app จริงแบบ no bundle:
   - `npm run build:release` จาก `D:/Orbit`
   - หรือ `npx tauri build --no-bundle`
4. เปิด app ที่ถูกต้อง:
   - `D:/Orbit/src-tauri/target/release/Orbit.exe`
5. verify process:
   - `Get-Process Orbit,orbit -ErrorAction SilentlyContinue | Select Id,ProcessName,Path,StartTime`

ถ้าเห็นหน้า error `127.0.0.1 refused` ให้ถือว่าเปิดผิด build artifact หรือ dev server mode หลุดเข้ามา ไม่ใช่ frontend production bundle ที่ถูกต้อง

## 22. Current source audit — 2026-06-24

ส่วนนี้สรุปจากไฟล์ปัจจุบันใน workspace หลังแก้ stale overlay config, manual hover detection, และ config migration แล้ว

### Root and project files

- `package.json`
  - app เป็น Vite + Tauri frontend แบบ vanilla TypeScript
  - scripts ปัจจุบัน:
    - `dev` -> Vite dev server
    - `build` -> `tsc && vite build`
    - `test:overlay-event` -> compile `src/overlayEventState.ts` ไป `.tmp/overlay-event-state` แล้วรัน Node regression test
    - `test:overlay-hit` -> compile `src/overlayHitTest.ts` ไป `.tmp/overlay-hit-test` แล้วรัน Node regression test
    - `test:hygiene` -> scan source ว่าไม่มี temporary debug logs / `console.log` ใน critical runtime files
    - `test:workflow` -> scan workflow contract สำคัญ เช่น tray reload ต้อง apply config และ notify overlay
    - `preview` -> Vite preview
    - `tauri` -> Tauri CLI
- `package-lock.json`
  - lockfile ของ npm dependencies ต้องเปลี่ยนคู่กับ `package.json` เฉพาะเมื่อ dependency เปลี่ยน
- `tsconfig.json`
  - strict TypeScript, `noUnusedLocals`, `noUnusedParameters`, `noFallthroughCasesInSwitch`
  - `noEmit: true` สำหรับ build ปกติ
- `vite.config.ts`
  - multi-entry build: `index.html` และ `settings.html`
  - dev server port 1420 strict
  - production output ไป `dist/`
- `.gitignore`
  - ignore `node_modules`, `dist`, `dist-ssr`, `.tmp`, `.cargo-target`, local/log noise
  - `.tmp` ใช้เก็บ compiled JS สำหรับ overlay hit-test regression
- `README.md`
  - ยังเป็น template README จาก Tauri + Vanilla TS ไม่ใช่ source of truth ของ Orbit behavior
- `plan.md`
  - product/architecture plan เดิมของ Orbit MVP
  - ยังคงมีประโยชน์เป็น intent ระดับ product แต่ runtime behavior ต้อง verify จาก source ปัจจุบัน
- `context.md`
  - handoff/source map หลักสำหรับ session ถัดไป
- `index.html`
  - overlay HTML/CSS inline และโหลด `/src/main.ts`
  - hover visual ใช้ `.radial-item.is-hovered`
  - ไม่ควรกลับไปพึ่ง `.radial-item:hover`
- `settings.html`
  - main settings UI shell และโหลด `/src/settings.ts`
  - มี dashboard/actions/profiles/settings pages
- `nul`
  - ไฟล์ชื่อผิดปกติขนาดเล็กใน root; ยังไม่ได้ใช้เป็น runtime source
- `.vscode/extensions.json`
  - recommend Tauri VS Code extension และ rust-analyzer

### Frontend source files

- `src/main.ts`
  - overlay frontend entrypoint
  - รับ `overlay-update` payload จาก Rust
  - รับ `overlay-config-reload` payload จาก Rust ตอน settings save/config reload โดยไม่เปิด overlay ที่ซ่อนอยู่
  - bootstrap config ด้วย `get_config` เพื่อให้ overlay มี state แรกแม้ event ยังไม่มา
  - build item DOM เฉพาะ action ที่มีจริง
  - คำนวณ item positions จาก `payload.radius_px`
  - เก็บ `hitItems` สำหรับ manual hover detection
  - ฟัง DOM `pointermove` เป็น best-effort
  - ฟัง Rust event `overlay-pointer-move` เป็น fallback สำหรับ transparent overlay
  - clear `hoveredItemId` ตอน `overlay-hidden`
- `src/overlayEventState.ts`
  - pure helper สำหรับ event-state transition ของ overlay frontend
  - `applyOverlayShowUpdate()` ใช้กับ `overlay-update` และทำให้ state visible
  - `applyOverlayConfigReload()` ใช้กับ `overlay-config-reload` และต้องไม่เปลี่ยน `isVisible`
  - `applyOverlayHidden()` clear visible + hovered state ตอน `overlay-hidden`
- `src/overlayHitTest.ts`
  - pure testable logic สำหรับ `findHoveredRadialSector`
  - input เป็น mouse position + center/deadzone/items (sector-based)
  - ignore empty/inactive action slot และ return null เมื่ออยู่ใน deadzone
- `src/settings.ts`
  - settings window logic
  - action grid add/edit/clear
  - activation trigger UI and validation
  - disabled apps management
  - save ผ่าน `save_config`
  - `saveConfig()` return `Promise<boolean>`; caller ต้อง await ผลลัพธ์ ห้าม fire-and-forget
  - ถ้า backend save fail ต้อง `reloadConfigFromBackend()` เพื่อคืน frontend state จาก backend source of truth แล้ว re-render UI
  - action modal และ disabled-app list ต้องรอผล save ก่อน confirm UI state
  - ไม่มี localStorage/sessionStorage เป็น source of truth
- `src/styles.css`
  - legacy/prototype CSS ไม่ใช่ overlay CSS หลัก
- `src/assets/*.svg`
  - template assets จาก Vite/Tauri ไม่ใช่ core Orbit runtime
- `tests/overlayHitTest.test.mjs`
  - Node regression test สำหรับ manual hover
  - ยืนยัน configured item hit, empty action slot ignored, center/no-hit returns null
- `tests/overlayEventState.test.mjs`
  - Node regression test สำหรับ overlay frontend event-state transitions
  - ยืนยัน config reload ไม่เปลี่ยน hidden overlay เป็น visible
- `tests/sourceHygiene.test.mjs`
  - Node regression test สำหรับ source hygiene
  - block `console.log`, `Temporary debug`, `[MouseState]`, และ paste-text value logging ใน critical runtime files
- `tests/workflowContracts.test.mjs`
  - Node regression test สำหรับ source-level workflow contracts
  - ตอนนี้ assert ว่า tray `Reload config` ต้อง load config, apply trigger config, และ call `reload_overlay_config`
  - assert ว่า settings UI ไม่มี `void saveConfig()` และ `saveConfig()` ต้อง return `Promise<boolean>`
  - assert ว่า settings UI มี `reloadConfigFromBackend()` และ save failure path เรียกใช้

### Tauri/Rust source files

- `src-tauri/src/main.rs`
  - thin binary entrypoint -> `orbit_app_lib::run()`
- `src-tauri/src/lib.rs`
  - app startup, single-instance guard, stale debug process cleanup, plugin setup, tray, overlay setup, trigger loop, close behavior
  - command handler exposes `get_config`, `save_config`, `open_config_path`, `get_system_status`
- `src-tauri/src/app.rs`
  - Orbit app-data paths via `directories::BaseDirs`
  - config/log/runtime trace/instance lock path helpers
  - `append_runtime_trace()` append-only troubleshooting trace helper
- `src-tauri/src/logging.rs`
  - tracing subscriber setup
  - writes stdout and `C:/Users/<user>/AppData/Roaming/Orbit/logs/orbit.log` when path available
- `src-tauri/src/commands.rs`
  - Tauri command boundary
  - `save_config()` validates, writes config, updates in-memory state, applies trigger config, and emits `overlay-config-reload`
  - `get_system_status()` powers dashboard counts/status
- `src-tauri/src/config/model.rs`
  - authoritative config schema
  - `OverlayConfig.animation_speed` and `hover_effects` have serde defaults for backward-compatible load
- `src-tauri/src/config/defaults.rs`
  - first-run/default config only
  - default actions are ChatGPT/Copy/Email/Terminal
  - defaults must not be merged back into user config that intentionally has empty actions
- `src-tauri/src/config/loader.rs`
  - load-or-create config from disk
  - invalid JSON/schema still rewrites default
  - compatible old config should deserialize with field defaults instead of losing user actions
- `src-tauri/src/config/validate.rs`
  - backend validation for schema version, trigger, overlay settings, action label/value, shortcuts
- `src-tauri/src/config/mod.rs`
  - config module exports
- `src-tauri/src/input/direction.rs`
  - sector calculation (`calculate_direction()`) is the current selection function
  - `calculate_item_hit_direction()` is dead code (test-only, no caller)
- `src-tauri/src/input/mouse_event.rs`
  - domain mouse event structs/enums from hook to state machine
- `src-tauri/src/input/trigger_state.rs`
  - pure state machine for activation flow
  - selection uses sector math + `deadzone_px`, filtered by active action directions
  - empty/inactive slots cancel rather than execute
- `src-tauri/src/input/mod.rs`
  - re-export input modules
- `src-tauri/src/hook.rs`
  - low-level Windows mouse/keyboard hook
  - sends activation/mouse events to trigger loop
  - stores runtime trigger config for mouse combo, keyboard shortcut, modifier mouse
  - temporary `[MouseState]` debug log ถูกลบแล้ว; อย่าใส่กลับโดยไม่มี feature flag/test boundary
- `src-tauri/src/trigger_loop.rs`
  - orchestrates hook -> state machine -> overlay/action
  - syncs config every loop
  - forwards global mouse move to overlay frontend while overlay visible
  - supplies active action directions to state machine
- `src-tauri/src/overlay.rs`
  - overlay payload construction and window control
  - fixed overlay coordinate space 440x440
  - `emit_pointer_move()` converts global screen coordinates to overlay-local coordinates
  - `reload_overlay_config()` is generic over Tauri runtime and emits `overlay-config-reload` so settings save/tray reload refreshes DOM without marking hidden overlay visible
- `src-tauri/src/runner.rs`
  - executes OpenUrl/OpenApp/OpenFolder/Hotkey/PasteText
  - hotkey/paste are Windows-only and use `enigo`; paste writes clipboard via `arboard`
  - PasteText ห้าม log ค่า text จริง เพราะอาจเป็น snippet ส่วนตัวหรือ secret; log ได้แค่ action type/metadata ที่ไม่เผย value
- `src-tauri/src/foreground.rs`
  - foreground executable detection and disabled-app matching
- `src-tauri/src/tray.rs`
  - tray menu: open app, autostart, reload config, open config folder, quit
  - reload config updates in-memory state, trigger config, and overlay frontend config via `reload_overlay_config`
- `src-tauri/build.rs`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`
  - Rust/Tauri build metadata is under `src-tauri/`; use Cargo commands from `D:/Orbit/src-tauri`

### Current regression commands

- `cargo test`
  - current passing count observed: 36 tests
  - covers config migration, validation, trigger state, hit direction, foreground matching, runner parsing, lock behavior
- `npm run test:overlay-hit`
  - covers frontend pure hit-test logic
- `npm run test:overlay-event`
  - covers frontend overlay event-state transitions so config reload does not open hidden overlay
- `npm run test:hygiene`
  - covers temporary debug/source hygiene and sensitive paste-text logging in critical runtime files
- `npm run test:workflow`
  - covers source-level workflow contracts such as tray reload notifying overlay
- `npm run build`
  - TypeScript + Vite production build

### Bugs fixed in this pass

- stale overlay config after save/delete:
  - `save_config()` now pushes fresh overlay config reload payload to overlay window
  - event is `overlay-config-reload`, not `overlay-update`, so hidden overlay does not become visible in frontend state
- stale overlay config after tray reload:
  - tray `Reload config` now calls `reload_overlay_config()` after replacing in-memory state
- stale overlay items after save/delete/reload:
  - backend payload และ `%APPDATA%/Orbit/config.json` อาจถูกต้องแล้ว แต่ frontend DOM ยัง stale ได้ถ้า reconcile incremental
  - `renderItems()` now removes all existing `.radial-item` nodes before rebuilding from payload
  - workflow test lock ไว้ว่า code path นี้ต้องอยู่
- settings save workflow:
  - `saveConfig()` now reports success/failure to callers
  - save failure reloads backend config and re-renders settings UI so frontend state returns to source of truth
  - action edit/clear and disabled-app mutations wait for save before confirming UI state
- transparent overlay hover unreliability:
  - CSS hover no longer source of truth
  - manual geometry hover via frontend helper plus Rust global mouse coordinates
  - hover now uses sector math + `deadzone_px`, not item-center hit radius
- empty action slot selection:
  - frontend ignores empty slots
  - backend state machine ignores inactive directions and cancels on empty/no-hit
- backend/frontend selection mismatch:
  - backend execute path now selects by direction after deadzone instead of exact item-circle hit
  - frontend hover helper changed from `findHoveredRadialItem()` to `findHoveredRadialSector()`
  - backend `selected` is now the visual source of truth so pointer hover cannot disagree with runtime selection
- hidden-window event timing:
  - overlay could miss a payload if emitted while webview was hidden or not fully resumed
  - `show_overlay()` now shows window first and Rust also applies payload by direct JS eval path
- config migration restoring default actions:
  - missing new overlay fields now get serde defaults
  - test proves `actions: {}` stays empty on load
- temporary debug log cleanup:
  - removed `[MouseState]` runtime log from hook path
  - `test:hygiene` prevents reintroducing temporary debug markers in critical files
- sensitive runtime log cleanup:
  - PasteText execution no longer logs the configured text value
  - `test:hygiene` covers this privacy boundary

### 2026-06-25 hover + real-time sync incident

ลำดับ root cause ที่เจอจริง:

1. backend เดิมเลือก action แบบ hit วง item ทำให้ลากถูกทิศแต่ไม่ execute ถ้าเมาส์ไม่ทับวง
2. หลังแก้ backend แล้ว frontend ยัง hover แบบ item-center อยู่ จึงเกิดอาการ "ใช้งานจริงได้บ้าง แต่ภาพ highlight ไม่ตรง"
3. หลังแก้ sector hover แล้ว ยังมีเคส config/save/delete ถูกต้องที่ backend แต่ overlay ยังแสดง item เก่า เพราะ DOM ฝั่ง frontend ค้าง
4. runtime trace ยืนยันได้ว่า payload backend ถูกต้องแล้ว เช่นเหลือ `up/right/down/left` แต่ overlay ยังวาด item เดิม แปลว่า defect อยู่ที่ webview/frontend sync
5. จึงต้อง harden เพิ่ม 3 จุดพร้อมกัน:
   - full rebuild ของ `.radial-item`
   - backend `selected` เป็น visual source of truth
   - direct apply payload path จาก Rust -> JS นอกเหนือจาก event ปกติ

วิธี debug ถ้าอาการนี้กลับมา:

- เช็ค `%APPDATA%/Orbit/config.json` ก่อนว่า config บน disk ตรงกับที่ user save ไหม
- เช็ค `%APPDATA%/Orbit/logs/orbit-runtime-trace.log` ว่า `overlay.show.payload`, `overlay.reload.payload`, `overlay.selection.payload` ส่ง direction อะไรจริง
- ถ้า trace ถูกแต่ภาพผิด ให้สงสัย frontend state/DOM sync ก่อน backend
- ถ้า backend `selected` ไม่มา ให้ไล่ `trigger_state.rs` กับ `trigger_loop.rs`
- ถ้า backend `selected` มาถูกแต่ hover/highlight ไม่ตรง ให้ไล่ `src/main.ts` กับ `src/overlayHitTest.ts`
