// The settings window writes these names into the config, so they must match the Rust model.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { MAX_SEQUENCE_STEPS, STEP_TYPES, SYSTEM_COMMANDS } from "../.tmp/action-types/actionTypes.js";

const model = readFileSync("src-tauri/src/config/model.rs", "utf8");
const validate = readFileSync("src-tauri/src/config/validate.rs", "utf8");

function variants(enumName) {
  const body = model.match(new RegExp(`pub enum ${enumName} \\{([\\s\\S]*?)\\n\\}`))[1];
  return [...body.matchAll(/^    ([A-Z]\w*)/gm)].map((m) => m[1].replace(/(?!^)([A-Z])/g, "_$1").toLowerCase());
}

assert.deepEqual(Object.keys(SYSTEM_COMMANDS), variants("SystemCommand"));
assert.deepEqual([...Object.keys(STEP_TYPES), "sequence", "group"], variants("ActionConfig"));
assert.equal(MAX_SEQUENCE_STEPS, Number(validate.match(/MAX_SEQUENCE_STEPS: usize = (\d+)/)[1]));

console.log("action type checks passed");
