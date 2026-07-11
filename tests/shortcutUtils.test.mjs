import assert from "node:assert/strict";
import {
  humanizeShortcut,
  normalizeShortcut,
  shortcutFromKeyboardEvent,
} from "../.tmp/shortcut-utils/shortcutUtils.js";

assert.equal(normalizeShortcut("shift+ctrl+p"), "ctrl+shift+p");
assert.equal(normalizeShortcut("meta+f5"), "win+f5");
assert.equal(normalizeShortcut("win+f5"), "win+f5");

assert.equal(humanizeShortcut("ctrl+pageup"), "Ctrl + Page Up");
assert.equal(humanizeShortcut("win+f5"), "Win + F5");

assert.equal(
  shortcutFromKeyboardEvent({
    ctrlKey: true,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    key: "PageUp",
  }),
  "ctrl+pageup",
);

assert.equal(
  shortcutFromKeyboardEvent({
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: true,
    key: "F5",
  }),
  "win+f5",
);

assert.equal(
  shortcutFromKeyboardEvent({
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    key: "Escape",
  }),
  "esc",
);

console.log("shortcut utils checks passed");
