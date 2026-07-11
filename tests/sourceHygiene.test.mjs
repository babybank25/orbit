import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const files = [
  "src/main.ts",
  "src/settings.ts",
  "src-tauri/src/hook.rs",
  "src-tauri/src/trigger_loop.rs",
  "src-tauri/src/overlay.rs",
  "src-tauri/src/runner.rs",
];

const forbiddenPatterns = [
  /console\.log/,
  /Temporary debug/i,
  /\[MouseState\]/,
  /Pasting text via clipboard overwrite: \{\}/,
];

const violations = [];
for (const file of files) {
  const content = readFileSync(file, "utf8");
  for (const pattern of forbiddenPatterns) {
    if (pattern.test(content)) {
      violations.push(`${file}: ${pattern}`);
    }
  }
}

assert.deepEqual(violations, []);

console.log("source hygiene checks passed");
