import assert from "node:assert/strict";
import { validateShortcut } from "../.tmp/shortcut-validation/shortcutValidation.js";

function normalizeShortcut(raw) {
  const tokens = raw
    .split("+")
    .map((part) => part.trim().toLowerCase())
    .filter(Boolean);
  const seen = new Set();
  const modifiers = [];
  let key = "";
  const order = ["ctrl", "alt", "shift", "meta"];
  for (const token of tokens) {
    if (seen.has(token)) continue;
    seen.add(token);
    if (order.includes(token) || token === "win") {
      modifiers.push(token === "meta" ? "win" : token);
    } else if (!key) {
      key = token;
    }
  }
  modifiers.sort((a, b) => order.indexOf(a === "win" ? "meta" : a) - order.indexOf(b === "win" ? "meta" : b));
  return [...modifiers, key].filter(Boolean).join("+");
}

assert.equal(validateShortcut("", normalizeShortcut), "Shortcut cannot be empty");
assert.equal(validateShortcut("ctrl+alt+delete", normalizeShortcut), "This shortcut is reserved by the system");
assert.equal(validateShortcut("a", normalizeShortcut), "Frequently typed keys require a modifier");
assert.equal(validateShortcut("ctrl+invalidkey", normalizeShortcut), "Shortcut key is not supported");
assert.equal(validateShortcut("ctrl+home", normalizeShortcut), null);
assert.equal(validateShortcut("ctrl+pageup", normalizeShortcut), null);
assert.equal(validateShortcut("win+f5", normalizeShortcut), "Windows key shortcuts are reserved");

console.log("shortcut validation checks passed");
