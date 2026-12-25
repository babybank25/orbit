import assert from "node:assert/strict";
import { hubIdleViewFor, hubViewFor } from "../.tmp/overlay-preview/overlayPreview.js";

assert.deepEqual(hubViewFor(null), { mode: "idle" });

assert.deepEqual(
  hubViewFor({ label: "New tab", icon: "keyboard", action_type: "hotkey", detail: "ctrl+shift+t" }),
  { mode: "preview", icon: "keyboard", label: "New tab", detail: "", keys: ["Ctrl", "Shift", "T"], favicon: null, image: null },
);

assert.deepEqual(
  hubViewFor({ label: "Address", icon: "content_paste", action_type: "paste_text", detail: "" }),
  { mode: "preview", icon: "content_paste", label: "Address", detail: "Paste text", keys: [], favicon: null, image: null },
);

assert.deepEqual(
  hubViewFor({ label: "Youtube", icon: "language", action_type: "open_url", detail: "youtube.com" }),
  { mode: "preview", icon: "language", label: "Youtube", detail: "youtube.com", keys: [], favicon: null, image: null },
);

// Malformed hotkey value must not produce empty chips.
assert.deepEqual(
  hubViewFor({ label: "K", icon: "keyboard", action_type: "hotkey", detail: " ctrl + +k " }).keys,
  ["Ctrl", "K"],
);

// Site assets travel with url previews; other kinds have none.
const yt = hubViewFor({
  label: "Youtube", icon: "language", action_type: "open_url", detail: "youtube.com",
  favicon: "C:/p/1-icon.svg", image: "C:/p/1-image.jpg",
});
assert.equal(yt.favicon, "C:/p/1-icon.svg");
assert.equal(yt.image, "C:/p/1-image.jpg");
const plain = hubViewFor({ label: "K", icon: "keyboard", action_type: "hotkey", detail: "ctrl+k" });
assert.equal(plain.favicon, null);
assert.equal(plain.image, null);

// The empty hub says what the centre does.
assert.deepEqual(hubIdleViewFor({ toggle_mode: true }), { icon: "close", title: "", hint: "Click to close" });
assert.deepEqual(hubIdleViewFor({ toggle_mode: false }), { icon: "close", title: "", hint: "Release to cancel" });
assert.deepEqual(
  hubIdleViewFor({ toggle_mode: true, group_label: "Sound" }),
  { icon: "back", title: "Sound", hint: "Click to go back" },
);
assert.deepEqual(
  hubIdleViewFor({ toggle_mode: false, group_label: "Sound" }),
  { icon: "back", title: "Sound", hint: "Rest to go back" },
);

console.log("overlay preview checks passed");
