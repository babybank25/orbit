# Overlay Hold Timeout Fix, Glass Redesign, Center Preview — Design

Date: 2026-12-04 · Status: approved in conversation (user: "เอาที่คุณเสนอเลย", "เริ่มลงมือทำได้เลย")

## Intent
Orbit is a hold-and-flick radial launcher. Three changes make it feel trustworthy and premium:
1. The overlay must never close by itself while the user is still holding the trigger.
2. The overlay and the settings app get an iOS-style liquid / matte glass look with texture, replacing the violet theme.
3. Hovering a slot shows a preview of what will run, in the center hub. The center stays the cancel zone.

## Goals / non-goals / anti-goals
- Goal: holding the trigger keeps the overlay open as long as the user is active; a stuck overlay can still be escaped.
- Goal: one coherent glass visual language across overlay and settings.
- Goal: preview tells the user *what* will happen (domain, exe, folder, keys) before release.
- Non-goal: bug "sometimes the overlay does not show" (R2). Parked by the user; symptom was "nothing happens at all" (press likely blocked by stale capture state). Revisit with hook tracing if it recurs.
- Non-goal: slide/carousel overlay (dropped by the user: too large).
- Anti-goal: any added trigger latency, or the center zone ever executing an action.
- Anti-goal: showing paste_text contents on screen (privacy while screen sharing).

## Bug: overlay disappears while held (R3)
**Root cause (evidence):** `MAX_OVERLAY_VISIBLE_MS = 5_000` in `src-tauri/src/input/trigger_state.rs` cancels every overlay 5 s after it was shown, regardless of input. `orbit-runtime-trace.log` shows cancels at 4999–5001 ms after `show_overlay`, including a session where selection updates kept arriving until the cancel.

**Why the timer existed:** a safety net for missed release events (stuck overlay that swallows clicks). Release handling is now covered for both release orders (uncommitted `hook.rs` work from plan 2026-09-18), so the net can be narrower.

**Fix:**
- Replace the "time since shown" cap with an **idle** cap: `MAX_OVERLAY_IDLE_MS = 30_000`. `OverlayVisible` tracks `last_activity_ms` (loop clock), refreshed by every mouse event the state machine handles. `tick` cancels only when idle longer than the cap.
- `handle_event(&event, now_ms)` receives the loop clock (hook timestamps use a different clock and must not be mixed).
- **Escape by click:** while the overlay is visible, any mouse button-down is forwarded by the hook as `MouseEventKind::ButtonDown` (still swallowed, as today) and the state machine returns `Cancel`. A stuck overlay is therefore always one click away from closing.
- Approaches considered: (a) idle cap + click escape — chosen; (b) poll physical button state via `GetAsyncKeyState` — rejected, the hook swallows the trigger button-down so the async state is not reliable for mouse triggers; (c) delete the timer — rejected, no recovery if the hook stops delivering events.

## Glass visual language
- Palette: neutral graphite glass, white text at 92/64/40 % opacity tiers, single metallic accent champagne `#D9BE8C` (hover `#E8D3A9`; user went blue → purple → "เรียบหรู" on 2026-12-04). Primary buttons: brushed champagne gradient with dark text; window controls: macOS traffic lights, muted until hovered, danger `#FF453A`, success `#30D158`. Violet tokens are removed.
- Material recipe (shared): translucent graphite fill (`rgba(28,30,36,0.55–0.72)`), 1 px inner hairline `rgba(255,255,255,0.14)`, top specular gradient, soft ambient shadow, and a **matte grain texture** (inline SVG `feTurbulence` data-URI, ~5 % opacity, no network asset).
- **Overlay:** the transparent overlay window cannot blur the desktop behind it (WebView2 sees only its own content), so the overlay uses the opaque-enough matte recipe instead of `backdrop-filter`. Items sit on a glass ring; a single **liquid lens** element glides to the selected slot (transform-only, spring-like easing) instead of per-item discs.
- **Settings window:** Windows **Acrylic** via Tauri `windowEffects` on the `main` window (`transparent: true`); Mica was tried first and rejected by the user as not transparent. Body tint `rgba(18,19,24,0.30)`. Only the outer layer is glass (light translucent sheet, hairline, top sheen); glass nested inside glass becomes a dark grouped sheet `rgba(0,0,0,0.24)` without blur, because stacked white + blur turned nested panels milky (user feedback).

## Center preview (R1)
- Payload: `OverlayItem` gains `detail: String`, computed in Rust (`overlay.rs`):
  - open_url → host without `www.` (e.g. `youtube.com`)
  - open_app → file name of the path (e.g. `Code.exe`)
  - open_folder → `…\\` + last path segment
  - hotkey → the raw value (frontend renders `+`-separated key chips)
  - paste_text → empty string (privacy; preview shows the label and "Paste text")
- Hub states: **idle** (pointer inside dead zone) shows a faint ✕ and "Release to cancel"; **preview** (a slot selected) expands the hub to ~124 px and shows icon, label, detail. Ring labels are hidden while a preview is shown.
- The TS bootstrap payload (`buildPayloadFromConfig`) sends `detail: ""`; Rust payloads replace it on every show. No duplicated derivation logic.

## Constraints
- Rust owns input/selection; frontend renders only. No new dependencies.
- Keep the uncommitted `hook.rs` release-order work; build on it.
- No commits unless asked. Release verification via `npm run build:release` in a VS 2022 developer shell.

## Left to the builder
- Exact easing curves, grain frequency, shadow values within the recipe.
- Settings markup restyle details, as long as tokens/recipe above are used and behavior/IDs are untouched.

## Site previews (added 2026-12-04, user picked option ก)
- For every open_url action (global + profiles) Orbit fetches the page once in the background (on Save and at startup, only when no icon is cached), reads `og:image`/`twitter:image` and the real site icon (SVG `<link rel=icon>` preferred → apple-touch-icon → any icon → `/favicon.ico`), and stores the raw files as `<orbit dir>/previews/<fnv64(url)>-{icon,image}.<ext>`.
- Limits: 6 s timeout, page 1 MB, asset 4 MB, http(s) only. Dependency added: `ureq 2` (no HTTP client existed). Files are served to the webviews via Tauri's asset protocol scoped to `$CONFIG/Orbit/previews/**`.
- Overlay: real icon replaces the generic glyph in the ring and hub; og:image is the dimmed hub backdrop. Settings action grid shows the same icons (`get_site_icons`). SVGs render through `<img>`, so embedded scripts never run.
- Trade-off accepted by the user: Orbit contacts the configured sites when fetching. Sites behind login (Gmail, Drive) yield their public/landing icon.
