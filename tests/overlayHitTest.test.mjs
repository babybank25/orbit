import assert from "node:assert/strict";
import { findHoveredRadialSector } from "../.tmp/overlay-hit-test/overlayHitTest.js";

const items = [
  { id: "up", action: true },
  { id: "right", action: true },
  { id: "down", action: false },
];

const options = { centerX: 220, centerY: 220, deadzonePx: 24, items: 8 };

assert.equal(findHoveredRadialSector(220, 175, items, options), "up");
assert.equal(findHoveredRadialSector(265, 220, items, options), "right");
assert.equal(findHoveredRadialSector(220, 265, items, options), null);
assert.equal(findHoveredRadialSector(220, 210, items, options), null);

console.log("overlay hit-test checks passed");
