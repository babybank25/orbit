import assert from "node:assert/strict";
import {
  applyOverlayConfigReload,
  applyOverlayShowUpdate,
  applyOverlayHidden,
} from "../.tmp/overlay-event-state/overlayEventState.js";

const hiddenState = { isVisible: false, hoveredItemId: null };

assert.deepEqual(
  applyOverlayConfigReload(hiddenState, { selected: null }),
  { isVisible: false, hoveredItemId: null },
);

assert.deepEqual(
  applyOverlayShowUpdate(hiddenState, { selected: "up" }),
  { isVisible: true, hoveredItemId: "up" },
);

assert.deepEqual(
  applyOverlayHidden({ isVisible: true, hoveredItemId: "up" }),
  { isVisible: false, hoveredItemId: null },
);

console.log("overlay event-state checks passed");
