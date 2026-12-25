import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { glyphHtml } from "./actionGlyphs";
import {
  applyOverlayConfigReload,
  applyOverlayHidden,
  applyOverlayShowUpdate,
} from "./overlayEventState";
import { hubIdleViewFor, hubViewFor } from "./overlayPreview";

interface OverlayItem {
  direction: string;
  label: string;
  action_type: string;
  icon: string;
  detail: string;
  image?: string | null;
  favicon?: string | null;
}

interface OverlayPayload {
  items: number;
  selected: string | null;
  action_items: OverlayItem[];
  deadzone_px: number;
  radius_px: number;
  show_labels: boolean;
  animation_speed: string;
  hover_effects: boolean;
  toggle_mode?: boolean;
  group_label?: string | null;
}

interface OverlayConfig {
  items: number;
  radius_px: number;
  show_labels: boolean;
  theme: string;
  animation_speed: string;
  hover_effects: boolean;
}

type ActionConfig =
  | { type: "open_url"; label: string; value: string }
  | { type: "open_app"; label: string; value: string }
  | { type: "open_folder"; label: string; value: string }
  | { type: "hotkey"; label: string; value: string }
  | { type: "paste_text"; label: string; value: string }
  | { type: "system"; label: string; value: string }
  | { type: "sequence"; label: string }
  | { type: "group"; label: string };

interface AppConfig {
  trigger: {
    trigger_type?: string;
    deadzone_px: number;
  };
  overlay: OverlayConfig;
  actions: Record<string, ActionConfig>;
}

declare global {
  interface Window {
    __orbitApplyOverlayPayload?: (payload: OverlayPayload, mode: OverlayMode) => void;
    __orbitSelect?: (direction: string | null) => void;
    __orbitPulse?: (direction: string) => void;
    __orbitOverlayHidden?: () => void;
  }
}

// Direction → [angle_deg from top, radius_px]
// 0° = up, clockwise
const DIR_ANGLES: Record<string, number> = {
  up: 0,
  up_right: 45,
  right: 90,
  down_right: 135,
  down: 180,
  down_left: 225,
  left: 270,
  up_left: 315,
};

const RADIUS_8 = 128;  // radius for 8 items
const RADIUS_4 = 118;  // radius for 4 items

const ITEM_SIZE = 78;     // keep in sync with .radial-item width in index.html
const HUB_MAX = 128;
const HUB_MIN = 72;

const menu = document.getElementById("menu")!;
const lens = document.getElementById("lens")!;
const hubIdle = document.getElementById("hub-idle")!;
const hubIdleIcon = document.getElementById("hub-idle-icon")!;
const hubIdleTitle = document.getElementById("hub-idle-title")!;
const hubIdleHint = document.getElementById("hub-idle-hint")!;
const hubPreview = document.getElementById("hub-preview")!;
const hubIcon = document.getElementById("hub-icon")!;
const hubFavicon = document.getElementById("hub-favicon") as HTMLImageElement;
const hubBackdrop = document.getElementById("hub-backdrop")!;
const hubLabel = document.getElementById("hub-label")!;
const hubDetail = document.getElementById("hub-detail")!;
const hubKeys = document.getElementById("hub-keys")!;
let currentItems: OverlayItem[] = [];
let isVisible = false;
let hoveredItemId: string | null = null;
let openingTimer: number | undefined;
let hubItemId: string | null = null;

function applyState(nextState: { isVisible: boolean; hoveredItemId: string | null }) {
  isVisible = nextState.isVisible;
  hoveredItemId = nextState.hoveredItemId;
}

for (const eventName of ["contextmenu", "mousedown", "mouseup", "click", "auxclick"]) {
  window.addEventListener(eventName, (event) => {
    event.preventDefault();
    event.stopPropagation();
  }, { capture: true });
}

function degToRad(deg: number) {
  return (deg * Math.PI) / 180;
}

const TYPE_ICONS: Record<Exclude<ActionConfig["type"], "system">, string> = {
  open_url: "language",
  open_app: "apps",
  open_folder: "folder_open",
  hotkey: "keyboard",
  paste_text: "content_paste",
  sequence: "sequence",
  group: "group",
};

function buildPayloadFromConfig(config: AppConfig): OverlayPayload {
  const order = config.overlay.items === 4
    ? ["up", "right", "down", "left"]
    : ["up", "up_right", "right", "down_right", "down", "down_left", "left", "up_left"];

  const action_items = order.flatMap((direction) => {
    const action = config.actions[direction];
    if (!action) {
      return [];
    }

    const icon = action.type === "system" ? action.value : TYPE_ICONS[action.type];

    // Rust fills the real preview detail on every show; bootstrap has none.
    return [{
      direction,
      label: action.label,
      action_type: action.type,
      icon,
      detail: "",
    }];
  });

  return {
    items: config.overlay.items,
    selected: null,
    action_items,
    deadzone_px: config.trigger.deadzone_px,
    radius_px: config.overlay.radius_px,
    show_labels: config.overlay.show_labels,
    animation_speed: config.overlay.animation_speed ?? "fast",
    hover_effects: config.overlay.hover_effects ?? true,
    toggle_mode: config.trigger.trigger_type === "toggle",
  };
}

// Maps animation_speed setting → duration in ms for CSS
const SPEED_MAP: Record<string, string> = {
  off: "0ms",
  fast: "120ms",
  normal: "200ms",
  slow: "320ms",
};

// Applies animation_speed and hover_effects from payload to CSS custom properties.
// index.html CSS reads --anim-speed and --hover-disc-opacity to respond.
function applyOverlaySettings(payload: OverlayPayload) {
  const root = document.documentElement;
  const speedMs = SPEED_MAP[payload.animation_speed] ?? "120ms";
  root.style.setProperty("--anim-speed", speedMs);
  // --hover-effects: 1 = enabled (disc visible on hover), 0 = disabled
  root.style.setProperty("--hover-effects", payload.hover_effects ? "1" : "0");
  const idle = hubIdleViewFor(payload);
  hubIdleIcon.innerHTML = glyphHtml(idle.icon);
  hubIdleTitle.textContent = idle.title;
  hubIdleTitle.hidden = idle.title.length === 0;
  hubIdleHint.textContent = idle.hint;
}

// Center hub + liquid lens follow the selected slot.
function renderHub() {
  const activeId = hoveredItemId;
  const item = currentItems.find((candidate) => candidate.direction === activeId) ?? null;
  const view = hubViewFor(item);
  const isPreview = view.mode === "preview";

  menu.classList.toggle("has-preview", isPreview);
  hubIdle.hidden = isPreview;
  hubPreview.hidden = !isPreview;

  const activeEl = activeId
    ? menu.querySelector<HTMLElement>(`.radial-item[data-dir="${activeId}"]`)
    : null;
  lens.classList.toggle("is-on", Boolean(activeEl));
  if (activeEl) {
    lens.style.setProperty("--tx", activeEl.style.getPropertyValue("--tx"));
    lens.style.setProperty("--ty", activeEl.style.getPropertyValue("--ty"));
  }

  const isNewItem = isPreview && hubItemId !== null && hubItemId !== activeId;
  hubItemId = isPreview ? activeId : null;
  if (isNewItem && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
    const duration = parseInt(document.documentElement.style.getPropertyValue("--anim-speed") || "120", 10);
    hubPreview.animate([{ opacity: 0.35, transform: "translateY(3px)" }, { opacity: 1, transform: "none" }], { duration, easing: "ease-out" });
  }

  if (view.mode !== "preview") {
    menu.classList.remove("has-backdrop");
    hubBackdrop.style.backgroundImage = "";
    return;
  }
  // Real site icon replaces the generic glyph; og:image becomes the hub backdrop.
  hubIcon.hidden = Boolean(view.favicon);
  hubFavicon.hidden = !view.favicon;
  if (view.favicon) {
    hubFavicon.src = convertFileSrc(view.favicon);
  }
  hubBackdrop.style.backgroundImage = view.image ? `url("${convertFileSrc(view.image)}")` : "";
  menu.classList.toggle("has-backdrop", Boolean(view.image));
  hubIcon.innerHTML = glyphHtml(view.icon);
  hubLabel.textContent = view.label;
  hubDetail.textContent = view.detail;
  hubDetail.hidden = view.detail.length === 0;
  hubKeys.replaceChildren(...view.keys.map((key) => {
    const chip = document.createElement("kbd");
    chip.textContent = key;
    return chip;
  }));
  hubKeys.hidden = view.keys.length === 0;
}

// Rust alone decides what is selected; the slots stay in place, so their
// transitions run and their icons are not loaded again.
function selectItem(direction: string | null) {
  if (hoveredItemId === direction) {
    return;
  }
  hoveredItemId = direction;
  menu.querySelectorAll<HTMLElement>(".radial-item").forEach((el) => {
    el.classList.toggle("is-hovered", el.dataset.dir === direction);
  });
  renderHub();
}

function renderItems(payload: OverlayPayload) {
  const { action_items, items, radius_px, show_labels } = payload;
  const radius = radius_px ?? (items === 8 ? RADIUS_8 : RADIUS_4);
  const isLabelVisible = show_labels ?? true;
  currentItems = action_items;

  // The hub may grow until it would touch the inner edge of the slots.
  const hubSize = Math.max(HUB_MIN, Math.min(HUB_MAX, 2 * (radius - ITEM_SIZE / 2) - 12));
  menu.style.setProperty("--hub-size", `${hubSize}px`);
  menu.style.setProperty("--ring-size", `${Math.round(radius * 2 + ITEM_SIZE + 14)}px`);

  menu.querySelectorAll<HTMLElement>(".radial-item").forEach((el) => el.remove());

  action_items.forEach((item) => {
    const angleDeg = DIR_ANGLES[item.direction] ?? 0;
    const angleRad = degToRad(angleDeg - 90); // -90 so 0° is top
    const tx = Math.cos(angleRad) * radius;
    const ty = Math.sin(angleRad) * radius;

    const el = document.createElement("div");
    el.className = "radial-item";
    el.dataset.dir = item.direction;

    let icon: HTMLElement;
    if (item.favicon) {
      const img = document.createElement("img");
      img.className = "site-icon";
      img.alt = "";
      img.src = convertFileSrc(item.favicon);
      icon = img;
    } else {
      icon = document.createElement("span");
      icon.className = "msr material-symbols-rounded";
      icon.innerHTML = glyphHtml(item.icon);
    }

    const label = document.createElement("span");
    label.className = "item-label";
    label.textContent = item.label;

    el.appendChild(icon);
    el.appendChild(label);
    menu.appendChild(el);

    if (label) {
      label.style.display = isLabelVisible ? "" : "none";
    }

    // Update position via CSS custom properties
    el.style.setProperty("--tx", `${tx}px`);
    el.style.setProperty("--ty", `${ty}px`);

    el.classList.toggle("is-hovered", item.direction === hoveredItemId);
  });

  renderHub();
}

async function bootstrapMenu() {
  try {
    const config = await invoke<AppConfig>("get_config");
    if (shownPayload) {
      return; // A wheel opened meanwhile and may show a group or a profile.
    }
    const payload = buildPayloadFromConfig(config);
    applyOverlaySettings(payload);
    renderItems(payload);
  } catch {
    // The overlay-update event will still populate the menu if config load fails.
  }
}

// "show" opens a wheel (a group's too), "reload" applies saved settings to an open one.
type OverlayMode = "show" | "reload";

let shownPayload: OverlayPayload | null = null;

function applyOverlayPayload(payload: OverlayPayload, mode: OverlayMode) {
  if (mode === "reload" && shownPayload) {
    // The trigger keeps running the actions the wheel was opened with (a group's
    // or a profile's), so new ones show from the next opening.
    const { action_items, group_label } = shownPayload;
    payload = { ...payload, action_items, group_label, selected: hoveredItemId };
  }
  shownPayload = payload;
  const replacesWheel = isVisible;
  applyOverlaySettings(payload);
  const nextState = mode === "reload" ? applyOverlayConfigReload : applyOverlayShowUpdate;
  applyState(nextState({ isVisible, hoveredItemId }, payload));
  renderItems(payload);
  if (mode === "show") {
    playOpening(replacesWheel);
  }
}

// Entering or leaving a group happens in place: only the slots move.
function playOpening(replacesWheel: boolean) {
  menu.classList.remove("is-hidden", "opening", "appearing");
  window.clearTimeout(openingTimer);
  const speed = parseInt(document.documentElement.style.getPropertyValue("--anim-speed"), 10);
  if (speed === 0) {
    return;
  }
  void menu.offsetWidth; // restarts the animations when one wheel replaces another
  menu.classList.add("opening");
  menu.classList.toggle("appearing", !replacesWheel);
  openingTimer = window.setTimeout(() => menu.classList.remove("opening", "appearing"), speed * 2);
}

// Rust calls these through eval: this window has no permission to listen to events.
window.__orbitApplyOverlayPayload = applyOverlayPayload;

window.__orbitSelect = selectItem;

window.__orbitPulse = (direction) => {
  menu.querySelector(`.radial-item[data-dir="${direction}"]`)?.animate(
    [{ scale: "0.84" }, { scale: "1" }],
    { duration: 160, easing: "ease-out" },
  );
};

window.__orbitOverlayHidden = () => {
  applyState(applyOverlayHidden({ isVisible, hoveredItemId }));
  window.clearTimeout(openingTimer);
  // Painted blank, or the next opening would flash this wheel for a frame.
  menu.classList.remove("opening", "appearing");
  menu.classList.add("is-hidden");
  renderHub();
};

void bootstrapMenu();
