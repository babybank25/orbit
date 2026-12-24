// Both pages download only the icons they name in &icon_names=. An icon that is
// used but not listed would render as its plain text name.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(path, "utf8");
const settingsTs = read("src/settings.ts");
const typeIcons = settingsTs.match(/const TYPE_ICON[^{]*\{([^}]*)\}/)[1];

function iconsIn(source) {
  const spans = [...source.matchAll(/<span[^>]*material-symbols[^>]*>([^<]*)</g)].map((m) => m[1]);
  return spans.flatMap((text) => (/^[a-z_]+$/.test(text) ? [text] : [...text.matchAll(/"([a-z_]+)"/g)].map((m) => m[1])));
}

const actionIcons = [...typeIcons.matchAll(/: "([a-z_]+)"/g)].map((m) => m[1]);
const assignedIcons = [...settingsTs.matchAll(/isError \? "([a-z_]+)" : "([a-z_]+)"/g)]
  .flatMap((m) => [m[1], m[2]])
  .filter((name) => !name.startsWith("text"));
assert.equal(actionIcons.length, 5);

const pages = {
  "index.html": [...iconsIn(read("index.html")), ...actionIcons],
  "settings.html": [...iconsIn(read("settings.html")), ...iconsIn(settingsTs), ...actionIcons, ...assignedIcons, "help"],
};

for (const [page, used] of Object.entries(pages)) {
  const listed = read(page).match(/icon_names=([a-z_,]+)/)[1].split(",");
  assert.deepEqual(listed, [...listed].sort(), `${page}: Google Fonts needs icon_names sorted`);
  assert.deepEqual([...new Set(used)].sort(), listed, `${page}: icon_names must match the icons in use`);
}

console.log("icon subset checks passed");
