import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const tray = readFileSync("src-tauri/src/tray.rs", "utf8");
const settings = readFileSync("src/settings.ts", "utf8");
const reloadBranch = tray.slice(
  tray.indexOf('"reload" =>'),
  tray.indexOf('"open_config" =>'),
);

assert.match(reloadBranch, /load_or_create_config/);
assert.match(reloadBranch, /apply_trigger_config/);
assert.match(reloadBranch, /reload_overlay_config/);
assert.doesNotMatch(settings, /void saveConfig\(\)/);
assert.match(settings, /async function saveConfig\(\): Promise<boolean>/);
assert.match(settings, /async function reloadConfigFromBackend\(\): Promise<void>/);
assert.match(settings, /await reloadConfigFromBackend\(\)/);

const overlayMain = readFileSync("src/main.ts", "utf8");
assert.ok(overlayMain.includes('menu.querySelectorAll<HTMLElement>(".radial-item").forEach((el) => el.remove())'));
assert.doesNotMatch(overlayMain, /existingItems/);
assert.match(overlayMain, /window\.__orbitApplyOverlayPayload/);

const overlayRust = readFileSync("src-tauri/src/overlay.rs", "utf8");
assert.match(overlayRust, /fn apply_overlay_payload/);
assert.match(overlayRust, /window\.eval\(script\)/);

console.log("workflow contract checks passed");
