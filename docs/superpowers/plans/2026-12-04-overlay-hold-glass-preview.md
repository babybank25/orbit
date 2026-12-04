# Overlay Hold Fix, Glass Redesign, Center Preview Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Keep the overlay open while the trigger is held, give overlay + settings an iOS liquid/matte glass look, and show a center-hub preview of the selected action.

**Architecture:** Rust state machine swaps the 5 s "since shown" cap for a 30 s idle cap plus click-to-cancel; the hook forwards button-downs while the overlay is visible. Rust adds a `detail` string per overlay item; the overlay frontend renders a hub with idle/preview states and a liquid selection lens. Settings gets Windows 11 Mica + glass tokens.

**Tech Stack:** Rust 2021, Tauri 2, windows-rs low-level hooks, TypeScript + Vite, Tailwind CDN (settings), node test scripts.

**Spec:** `docs/superpowers/specs/2026-12-04-overlay-hold-glass-preview-design.md`

## Global Constraints
- `MAX_OVERLAY_IDLE_MS = 30_000`; the old `MAX_OVERLAY_VISIBLE_MS` is removed.
- Palette: accent `#0A84FF` (hover `#409CFF`), danger `#FF453A`, success `#30D158`, graphite glass fill `rgba(28,30,36,0.55–0.72)`, hairline `rgba(255,255,255,0.14)`; no violet tokens remain in `index.html`/`settings.html`.
- Grain texture is an inline SVG `feTurbulence` data-URI (no new network asset).
- paste_text detail is always `""`.
- No new dependencies. Keep the uncommitted `hook.rs` release-order work. No commits unless the user asks.
- Rust commands run in a VS 2022 developer environment.

## Review Focus
- Holding perfectly still for > 30 s cancels (by design); holding and moving for 60 s must NOT cancel → test in Task 1.
- Clock mixing: activity must use the loop clock, never `MouseEvent.timestamp_ms` → Task 1 test passes a loop time different from the event timestamp.
- A button-down that starts an activation must not be forwarded as a cancel → Task 2 forwards only when `overlay_active` is already true.
- URL without scheme / with port / with `www.`; app path with forward slashes; folder path ending in a separator → Task 3 tests.
- Overlay with `show_labels=false` and 4 items still positions the hub/lens correctly → manual check in Task 6.

---

### Task 1: Idle cap and click-to-cancel in the state machine

**Files:**
- Modify: `src-tauri/src/input/trigger_state.rs` (const, `TriggerState::OverlayVisible`, `handle_event`, `tick`, tests incl. proptest `prop_overlay_timeout` and `overlay_times_out_and_cancels`)
- Modify: `src-tauri/src/trigger_loop.rs` (call `state_machine.handle_event(&event, elapsed_ms(clock_start))`)

**Interfaces:**
- Produces: `pub fn handle_event(&mut self, event: &MouseEvent, now_ms: u64) -> TriggerCommand`; `TriggerState::OverlayVisible { origin, selected, last_activity_ms }` (field `shown_at_ms` renamed to `last_activity_ms`).
- Behaviour: Move → refresh `last_activity_ms = now_ms`, selection logic unchanged. `ButtonDown(_)` while OverlayVisible → state Idle, `Cancel`. `tick(now)` cancels iff `now - last_activity_ms > MAX_OVERLAY_IDLE_MS`.

- [ ] **Step 1: Write failing tests**
  - `overlay_stays_open_while_user_keeps_moving`: show at 220; send Move events every 1000 ms (loop time) until 60_220 with event `timestamp_ms: 5`; every `tick(t)` returns `None`; state still OverlayVisible.
  - `overlay_cancels_after_idle_cap`: show at 220; `tick(220 + 30_000)` → None; `tick(220 + 30_001)` → `Cancel`, state Idle.
  - `button_down_while_visible_cancels`: show; `handle_event(ButtonDown(Left), now)` → `Cancel`, state Idle.
  - `button_down_while_pending_is_ignored`: start_activation, no tick; `handle_event(ButtonDown(Left), 50)` → `None`, state Pending.
  - Rewrite `prop_overlay_timeout` against `MAX_OVERLAY_IDLE_MS`.
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml trigger_state`** — expected: compile errors / failures on the new tests.
- [ ] **Step 3: Implement** the interfaces above; update existing test call sites to pass a loop time; update `trigger_loop.rs` call site.
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml`** — expected: all pass.

### Task 2: Hook forwards button-downs while the overlay is visible

**Files:**
- Modify: `src-tauri/src/hook.rs` (`mouse_proc`, pure helper + test module)

**Interfaces:**
- Consumes: Task 1 `ButtonDown` handling.
- Produces: `pub(crate) fn should_forward_button_down(overlay_active: bool, is_down: bool) -> bool` (true iff both). In `mouse_proc`, right after `mouse_button_from_event` yields `(button, is_down)`, when the helper is true send `HookEvent::Mouse(MouseEvent { kind: ButtonDown(button), x, y, timestamp_ms: ms.time as u64, injected: false })`. The existing blocking (`LRESULT(1)`) stays unchanged.

- [ ] **Step 1: Failing test** `button_down_forwarded_only_while_overlay_visible`: (true,true)→true; (false,true)→false; (true,false)→false.
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml hook::tests::button_down`** — FAIL (missing fn).
- [ ] **Step 3: Implement helper + call.**
- [ ] **Step 4: Run full `cargo test` and `cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings`** — pass.

### Task 3: Preview detail in the overlay payload

**Files:**
- Modify: `src-tauri/src/overlay.rs` (`OverlayItem`, `build_action_items`, new fn + tests)

**Interfaces:**
- Produces: `OverlayItem.detail: String`; `fn action_detail(action: &ActionConfig) -> String`.

- [ ] **Step 1: Failing tests** `action_detail_*`:
  - OpenUrl `https://www.youtube.com/` → `youtube.com`; `https://www.facebook.com/?locale=th_TH` → `facebook.com`; `localhost:3000/x` → `localhost:3000`; `http://GitHub.com/dashboard` → `github.com`.
  - OpenApp `C:\\Program Files\\Code\\Code.exe` → `Code.exe`; `C:/tools/app.exe` → `app.exe`.
  - OpenFolder `D:\\Work\\Downloads\\` → `…\\Downloads`.
  - Hotkey `ctrl+shift+t` → `ctrl+shift+t`.
  - PasteText (any) → `""`.
- [ ] **Step 2: Run `cargo test ... overlay::tests::action_detail`** — FAIL.
- [ ] **Step 3: Implement** with std string ops only (strip scheme up to `://`, cut at first `/ ? #`, lowercase, strip leading `www.`; path segments split on `\\` and `/`, ignoring empty trailing).
- [ ] **Step 4: Run full `cargo test`** — pass.

### Task 4: Overlay glass + center hub preview

**Files:**
- Create: `src/overlayPreview.ts`, `tests/overlayPreview.test.mjs`
- Modify: `package.json` (script `test:overlay-preview`, same shape as `test:overlay-hit`), `src/main.ts`, `index.html`

**Interfaces:**
- Consumes: Task 3 `detail`.
- Produces (`src/overlayPreview.ts`):
  - `export type HubView = { mode: "idle" } | { mode: "preview"; icon: string; label: string; detail: string; keys: string[] }`
  - `export function hubViewFor(item: { label: string; icon: string; action_type: string; detail: string } | null): HubView` — null → idle; hotkey → `keys` = detail split on `+`, trimmed, non-empty, each capitalised (`ctrl`→`Ctrl`), `detail: ""`; paste_text → `detail: "Paste text"`, `keys: []`; others → detail as is, `keys: []`.
- main.ts: `OverlayItem` gains `detail`; `buildPayloadFromConfig` sets `detail: ""`; one hub element (`#hub`) and one lens element (`#lens`) are rendered; `setHoveredItem`/`renderItems` update hub via `hubViewFor` and move lens to the active item's `--tx/--ty`; `#menu` gets class `has-preview` while a preview is shown (CSS hides `.item-label` then).
- index.html: replace violet styles with the spec's glass recipe; hub idle = faint `close` icon + "Release to cancel" (≤72 px); preview = hub ~124 px with icon, label, detail or key chips; lens transitions on `transform` only; keep `prefers-reduced-motion` handling and `--anim-speed`/`--hover-effects` hooks (`--hover-effects: 0` hides the lens).

- [ ] **Step 1: Failing tests** in `tests/overlayPreview.test.mjs` (import from `.tmp/overlay-preview/overlayPreview.js`): null → `{mode:"idle"}`; hotkey `ctrl+shift+t` → keys `["Ctrl","Shift","T"]`; paste_text → detail `"Paste text"`; open_url detail passthrough.
- [ ] **Step 2: Run `npm run test:overlay-preview`** — FAIL (module missing).
- [ ] **Step 3: Implement `overlayPreview.ts`**, then main.ts + index.html.
- [ ] **Step 4: Run `npm run test:overlay-preview && npm run test:overlay-hit && npm run test:overlay-event && npm run build`** — pass.

### Task 5: Settings window glass + Mica (delegated to codex)

**Files:**
- Modify: `src-tauri/tauri.conf.json` (main window: `"transparent": true`, `"windowEffects": { "effects": ["mica"] }`)
- Modify: `settings.html` (Tailwind color tokens + `<style>` only; markup classes may change, element IDs and structure that `src/settings.ts` queries must not)

**Interfaces:**
- Tokens: primary → `#0A84FF`, on-primary `#ffffff`, primary-container `rgba(10,132,255,0.18)`, error `#FF453A`, surfaces → graphite glass values; body background = semi-opaque graphite fallback (`rgba(18,19,24,0.78)`) + grain; cards/panels use `.glass` class (fill, hairline, specular, `backdrop-filter: blur(24px) saturate(160%)`).

- [ ] **Step 1:** Record all `id="…"` in settings.html before the change.
- [ ] **Step 2:** Apply restyle.
- [ ] **Step 3:** Verify the same id set exists after; `grep -i -E "7c3aed|d2bbff|a855f7|9333ea|violet|purple" settings.html index.html` → no matches; `npm run build` passes.

### Task 6: Release build and live check
- [ ] Run `npm run build:release` (VS 2022 dev env). Expected: `src-tauri/target/release/Orbit.exe` built.
- [ ] Launch, open the overlay, hold > 6 s while moving (must stay open), click another button (must cancel), screenshot overlay idle + preview and the settings window; check 4-item / labels-off layout.
