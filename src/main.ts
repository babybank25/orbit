import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { glyphHtml } from "./actionGlyphs";
import {
  applyOverlayConfigReload,
  applyOverlayHidden,
  applyOverlayShowUpdate,
} from "./overlayEventState";
import { findHoveredRadialSector, type RadialSectorItem } from "./overlayHitTest";
import { hubViewFor } from "./overlayPreview";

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
let selectedItemId: string | null = null;
let hoverItems: RadialSectorItem[] = [];
let hoverItemCount = 8;
let hoverDeadzonePx = 24;
let openingTimer: number | undefined;
let openedAt = 0;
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
  // Toggle mode closes by clicking, hold mode by releasing.
  const idleText = document.getElementById("hub-idle-text");
  if (idleText) {
    idleText.innerHTML = payload.toggle_mode ? "Click<br/>to close" : "Release<br/>to cancel";
  }
}

// Center hub + liquid lens follow the active slot (hover, else backend selection).
function renderHub() {
  const activeId = hoveredItemId ?? selectedItemId;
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

function setHoveredItem(nextHovered: string | null) {
  if (hoveredItemId === nextHovered) {
    return;
  }
  hoveredItemId = nextHovered;
  menu.querySelectorAll<HTMLElement>(".radial-item").forEach((el) => {
    el.classList.toggle("is-hovered", el.dataset.dir === hoveredItemId);
  });
  renderHub();
}

function updateHover(mouseX: number, mouseY: number) {
  if (selectedItemId) {
    return;
  }
  setHoveredItem(findHoveredRadialSector(mouseX, mouseY, hoverItems, {
    centerX: menu.clientWidth / 2,
    centerY: menu.clientHeight / 2,
    deadzonePx: hoverDeadzonePx,
    items: hoverItemCount,
  }));
}

function updateHoverFromPointerEvent(event: PointerEvent) {
  if (!isVisible) {
    return;
  }
  const rect = menu.getBoundingClientRect();
  updateHover(event.clientX - rect.left, event.clientY - rect.top);
}

function renderItems(payload: OverlayPayload) {
  const { action_items, selected, items, deadzone_px, radius_px, show_labels } = payload;
  selectedItemId = selected;
  const radius = radius_px ?? (items === 8 ? RADIUS_8 : RADIUS_4);
  const isLabelVisible = show_labels ?? true;
  const desiredDirs = new Set(action_items.map((item) => item.direction));
  hoverItems = action_items.map((item) => ({
    id: item.direction,
    action: true,
  }));
  hoverItemCount = items;
  hoverDeadzonePx = deadzone_px;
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

    const isSelected = selected === item.direction;
    const isActive = isSelected || item.direction === hoveredItemId;
    const el = document.createElement("div");
    el.className = "radial-item";
    // Slots are rebuilt on every payload: resume the opening motion, don't restart it.
    if (menu.classList.contains("opening")) {
      el.style.animationDelay = `${openedAt - performance.now()}ms`;
    }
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

    // Update selection state
    el.classList.toggle("selected", isSelected);
    el.classList.toggle("is-hovered", isActive);
  });

  if (hoveredItemId && !desiredDirs.has(hoveredItemId)) {
    setHoveredItem(null);
  }
  renderHub();
}

window.addEventListener("pointermove", updateHoverFromPointerEvent, { capture: true });
document.addEventListener("pointermove", updateHoverFromPointerEvent, { capture: true });

async function bootstrapMenu() {
  try {
    const config = await invoke<AppConfig>("get_config");
    const payload = buildPayloadFromConfig(config);
    applyOverlaySettings(payload);
    renderItems(payload);
  } catch {
    // The overlay-update event will still populate the menu if config load fails.
  }
}

// "show" opens the wheel, "group" replaces it with a group's own wheel, "update"
// follows the selection and "reload" applies saved settings.
type OverlayMode = "show" | "group" | "update" | "reload";

let shownPayload: OverlayPayload | null = null;

function applyOverlayPayload(payload: OverlayPayload, mode: OverlayMode) {
  if (mode === "reload" && shownPayload) {
    // The trigger keeps running the actions the wheel was opened with (a group's
    // or a profile's), so new ones show from the next opening.
    payload = { ...payload, action_items: shownPayload.action_items, selected: shownPayload.selected };
  }
  shownPayload = payload;
  applyOverlaySettings(payload);
  const opens = mode === "group" || (mode === "show" && !isVisible);
  const nextState = mode === "reload" ? applyOverlayConfigReload : applyOverlayShowUpdate;
  applyState(nextState({ isVisible, hoveredItemId }, payload));
  renderItems(payload);
  if (opens) {
    menu.style.animation = "";
    void menu.offsetWidth;
    const root = document.documentElement;
    const speed = root.style.getPropertyValue("--anim-speed");
    if (speed !== "0ms") {
      openedAt = performance.now();
      menu.classList.add("opening");
      window.clearTimeout(openingTimer);
      openingTimer = window.setTimeout(() => menu.classList.remove("opening"), parseInt(speed || "120", 10) * 2);
      menu.style.animation = `menuIn ${speed || "120ms"} cubic-bezier(0.2, 0.8, 0.2, 1) both`;
    } else {
      menu.style.opacity = "1";
      menu.style.transform = "scale(1)";
    }
  }
}

// Rust calls these through eval: this window has no permission to listen to events.
window.__orbitApplyOverlayPayload = applyOverlayPayload;

window.__orbitOverlayHidden = () => {
  applyState(applyOverlayHidden({ isVisible, hoveredItemId }));
  selectedItemId = null;
  setHoveredItem(null);
  renderHub();
  menu.style.animation = "";
  window.clearTimeout(openingTimer);
  menu.classList.remove("opening");
};

void bootstrapMenu();
