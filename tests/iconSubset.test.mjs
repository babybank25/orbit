// The bundled icon fonts hold only the icons named in their CSS file. An icon that
// is used but missing there would render as its plain text name. Nothing may load
// from the network: the windows have to work offline.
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
  "src/icons/rounded.css": [...iconsIn(read("index.html")), ...actionIcons],
  "src/icons/outlined.css": [...iconsIn(read("settings.html")), ...iconsIn(settingsTs), ...actionIcons, ...assignedIcons, "help"],
};

for (const [page, used] of Object.entries(pages)) {
  const listed = read(page).match(/icon_names=([a-z_,]+)/)[1].split(",");
  assert.deepEqual([...new Set(used)].sort(), listed, `${page}: update the list in scripts/update-icon-fonts.mjs and run it`);
}

for (const page of ["index.html", "settings.html"]) {
  assert.doesNotMatch(read(page), /<(?:script|link)[^>]*(?:src|href)="https?:/, `${page}: assets must be bundled`);
}

console.log("icon subset checks passed");
