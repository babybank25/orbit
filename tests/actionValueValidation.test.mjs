import assert from "node:assert/strict";
import { validateActionValue, validateSteps } from "../.tmp/action-value-validation/actionValueValidation.js";

assert.equal(validateActionValue("open_url", ""), "Value cannot be empty");
assert.equal(validateActionValue("open_url", "ftp://example.com"), "URL must start with http:// or https://");
assert.equal(validateActionValue("open_url", "https://example.com"), null);

assert.equal(validateActionValue("hotkey", "ctrl+invalidkey"), "Unsupported hotkey key: invalidkey");
assert.equal(validateActionValue("hotkey", "ctrl+shift+a+b"), "Hotkey must contain exactly one main key");
assert.equal(validateActionValue("hotkey", "ctrl+shift"), "Hotkey must contain a main key");
assert.equal(validateActionValue("hotkey", "ctrl+home"), null);
assert.equal(validateActionValue("hotkey", "enter"), null);
assert.equal(validateActionValue("hotkey", "win+f5"), null);

assert.equal(validateActionValue("system", "volume_up"), null);

assert.equal(validateSteps([{ type: "open_app", value: "wt.exe" }, { type: "system", value: "volume_mute" }]), null);
assert.equal(validateSteps([{ type: "open_app", value: "wt.exe" }, { type: "hotkey", value: "ctrl" }]), "Step 2: Hotkey must contain a main key");
assert.equal(validateSteps([{ type: "open_app", value: "" }]), "Step 1: Value cannot be empty");

console.log("action value validation checks passed");
