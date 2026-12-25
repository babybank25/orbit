import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { glyphHtml } from "./actionGlyphs";
import { PASTE_HINT, STEP_TYPES, SYSTEM_COMMANDS, VALUE_HINT, type ActionConfig, type ActionStep, type GroupAction } from "./actionTypes";
import { validateActionValue, validateSteps } from "./actionValueValidation";
import { validateShortcut } from "./shortcutValidation";
import { escapeHtml } from "./htmlEscape";
import { enhanceSelects } from "./iosSelect";
import { humanizeShortcut, normalizeShortcut, shortcutFromKeyboardEvent } from "./shortcutUtils";
import { addStep, fillOptions, readSteps, renderSteps } from "./stepsEditor";

interface TriggerConfig { trigger_type: string; hold_ms: number; deadzone_px: number; }
interface OverlayConfig {
  items: number;
  radius_px: number;
  show_labels: boolean;
  theme: string;
  animation_speed?: "off" | "fast" | "normal" | "slow";
  hover_effects?: boolean;
}
type ActivationTriggerType = "mouse_combo" | "keyboard_shortcut" | "modifier_mouse";
type ActivationMouseCombo = "left_right_click" | "middle_mouse" | "mouse_button_4" | "mouse_button_5" | "double_right_click";
type ActivationModifierKey = "ctrl" | "alt" | "shift";
type ActivationMouseButton = "left_click" | "right_click" | "middle_click" | "mouse_button_4" | "mouse_button_5";
interface ActivationModifierMouse {
  modifier: ActivationModifierKey;
  mouse_button: ActivationMouseButton;
}

interface AppConfig {
  schema_version: number;
  trigger: TriggerConfig;
  activation_trigger_type: ActivationTriggerType;
  activation_shortcut: string;
  activation_mouse_combo: ActivationMouseCombo;
  activation_modifier_mouse: ActivationModifierMouse;
  overlay: OverlayConfig;
  actions: Record<string, ActionConfig>;
  disabled_apps: string[];
  profiles: AppProfile[];
}

interface AppProfile {
  name: string;
  match_apps: string[];
  actions: Record<string, ActionConfig>;
}

interface RunningApp {
  exe: string;
  title: string;
}

interface SystemStatus {
  hook_active: boolean;
  hook_enabled: boolean;
  action_count: number;
  activation_summary: string;
  overlay_items: number;
  radius_px: number;
  show_labels: boolean;
}

const DEFAULT_ACTIVATION: Pick<
  AppConfig,
  "activation_trigger_type" | "activation_shortcut" | "activation_mouse_combo" | "activation_modifier_mouse"
> = {
  activation_trigger_type: "mouse_combo",
  activation_shortcut: "ctrl+space",
  activation_mouse_combo: "left_right_click",
  activation_modifier_mouse: {
    modifier: "ctrl",
    mouse_button: "right_click",
  },
};

const GRID_LAYOUT = [
  "up_left", "up", "up_right",
  "left", null, "right",
  "down_left", "down", "down_right",
];

const DIR_LABEL: Record<string, string> = {
  up: "Up", up_right: "↗", right: "Right",
  down_right: "↘", down: "Down", down_left: "↙",
  left: "Left", up_left: "↖",
};

const TYPE_ICON: Record<string, string> = {
  open_url: "language", open_app: "apps",
  open_folder: "folder_open", hotkey: "keyboard",
  paste_text: "content_paste",
};

const BACK_ICON =
  '<svg viewBox="0 0 24 24" class="w-6 h-6" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 12H5M11 6l-6 6 6 6"/></svg>';

const MOUSE_COMBO_LABEL: Record<ActivationMouseCombo, string> = {
  left_right_click: "Left Click + Right Click",
  middle_mouse: "Middle Mouse",
  mouse_button_4: "Mouse Button 4",
  mouse_button_5: "Mouse Button 5",
  double_right_click: "Double Right Click",
};

const MODIFIER_MOUSE_LABEL: Record<string, string> = {
  "ctrl:right_click": "Ctrl + Right Click",
  "alt:right_click": "Alt + Right Click",
  "shift:right_click": "Shift + Right Click",
  "ctrl:middle_click": "Ctrl + Middle Click",
};

let config: AppConfig | null = null;
let editingDir: string | null = null;
let isRecordingShortcut = false;
// Which action set the Actions grid is editing: null = Default (global), else profile index.
let activeProfileIndex: number | null = null;
let editingProfileIndex: number | null = null;
// Direction of the group whose actions the grid is editing, null at the top level.
let openGroupDir: string | null = null;
// Running-apps picker state.
let pickerApps: RunningApp[] = [];
let pickerSelected = new Set<string>();
let pickerTargetInputId = "profile-apps";

/// The selected action set (global actions or the selected profile's).
function selectedActionSet(): Record<string, ActionConfig> {
  if (!config) return {};
  if (activeProfileIndex === null) return config.actions;
  const p = config.profiles[activeProfileIndex];
  return p ? p.actions : config.actions;
}

function openGroup(): GroupAction | null {
  const action = openGroupDir ? selectedActionSet()[openGroupDir] : undefined;
  return action?.type === "group" ? action : null;
}

/// The actions the grid is editing: those of the open group, else the selected set.
function currentActions(): Record<string, ActionConfig> {
  return openGroup()?.actions ?? selectedActionSet();
}

function enterGroup(dir: string) {
  openGroupDir = dir;
  renderGrid();
  playGridEntrance();
}

/// Back to the top level. An open action modal belongs to a slot of the group, so it closes too.
function leaveGroup() {
  if (!openGroupDir) return;
  openGroupDir = null;
  closeModal();
}

function backToActionSet() {
  leaveGroup();
  renderGrid();
  playGridEntrance();
}

let toastTimer: number | undefined;

function showToast(msg: string, isError = false) {
  const toast = document.getElementById("toast")!;
  const icon = document.getElementById("toast-icon")!;
  const msgEl = document.getElementById("toast-msg")!;
  icon.textContent = isError ? "error" : "check_circle";
  icon.className = `material-symbols-outlined text-base thin ${isError ? "text-error" : "text-primary"}`;
  msgEl.textContent = msg;
  toast.classList.remove("hidden");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toast.classList.add("hidden"), 2500);
}

function setActivationError(message: string) {
  const el = document.getElementById("activation-error")!;
  el.textContent = message;
  el.classList.toggle("hidden", !message);
}

function formatActivationSummary(source: Pick<AppConfig, "activation_trigger_type" | "activation_shortcut" | "activation_mouse_combo" | "activation_modifier_mouse">): string {
  switch (source.activation_trigger_type) {
    case "mouse_combo":
      return MOUSE_COMBO_LABEL[source.activation_mouse_combo];
    case "keyboard_shortcut":
      return humanizeShortcut(source.activation_shortcut);
    case "modifier_mouse":
      return MODIFIER_MOUSE_LABEL[`${source.activation_modifier_mouse.modifier}:${source.activation_modifier_mouse.mouse_button}`] ?? "Modifier + Mouse";
  }
}

// Raw open_url or open_app value -> cached real icon path (filled in the background).
let siteIcons: Record<string, string> = {};

async function refreshSiteIcons(): Promise<void> {
  try {
    siteIcons = await invoke<Record<string, string>>("get_site_icons");
    renderGrid();
  } catch {
    // Icons are decoration; the grid already shows the generic glyphs.
  }
}

function renderGroupPath() {
  const group = openGroup();
  document.getElementById("group-path")!.classList.toggle("hidden", !group);
  if (!group) return;
  const profile = activeProfileIndex === null ? undefined : config?.profiles[activeProfileIndex];
  document.getElementById("group-path-set")!.textContent = profile ? profile.name : "Default (all apps)";
  document.getElementById("group-path-name")!.textContent = group.label;
}

function backCell(): HTMLElement {
  const cell = document.createElement("button");
  cell.type = "button";
  cell.className = "aspect-square rounded-full border-2 border-white/10 flex flex-col items-center justify-center gap-1 bg-surface-container text-on-surface-variant hover:text-on-surface hover:border-white/20 transition-colors";
  cell.innerHTML = `${BACK_ICON}<span class="text-2xs">Back</span>`;
  cell.addEventListener("click", backToActionSet);
  return cell;
}

function actionGlyph(action: ActionConfig): string {
  const icon = action.type === "open_url" || action.type === "open_app" ? siteIcons[action.value] : undefined;
  if (icon) return `<img src="${convertFileSrc(icon)}" alt="" class="w-7 h-7 object-contain rounded-md">`;
  if (action.type === "system" || action.type === "sequence" || action.type === "group") {
    const name = action.type === "system" ? action.value : action.type;
    return `<span class="h-7 flex items-center text-xl text-on-surface">${glyphHtml(name)}</span>`;
  }
  return `<span class="material-symbols-outlined text-xl text-on-surface" style="font-variation-settings:'FILL' 0,'wght' 200">${TYPE_ICON[action.type] ?? "help"}</span>`;
}

function renderGrid() {
  if (!openGroup()) openGroupDir = null;
  renderGroupPath();
  const grid = document.getElementById("radial-grid")!;
  grid.innerHTML = "";

  GRID_LAYOUT.forEach((dir, i) => {
    const isBack = !dir && openGroupDir !== null;
    const cell = isBack ? backCell() : document.createElement("div");
    cell.style.setProperty("--i", String(i));
    if (isBack) {
      grid.appendChild(cell);
      return;
    }

    if (!dir) {
      cell.className = "aspect-square rounded-full border-2 border-white/10 flex items-center justify-center bg-surface-container";
      cell.innerHTML = `<img src="/orbit-mark.svg" alt="" class="w-12 h-12 opacity-50 grayscale"/>`;
      grid.appendChild(cell);
      return;
    }

    const action = currentActions()[dir];
    const isConfigured = !!action;
    cell.className = `direction-card aspect-square rounded-xl border flex flex-col items-center justify-center gap-1.5 cursor-pointer p-2 text-center ${
      isConfigured
        ? "configured"
        : "border-white/10 bg-surface-container hover:border-white/20"
    }`;
    cell.dataset.dir = dir;

    if (isConfigured && action) {
      cell.innerHTML = `
        ${actionGlyph(action)}
        <p class="text-2xs font-semibold text-on-surface truncate w-full px-1">${escapeHtml(action.label)}</p>
        <p class="text-2xs text-on-surface-variant">${DIR_LABEL[dir] ?? dir}</p>
      `;
    } else {
      cell.innerHTML = `
        <span class="material-symbols-outlined text-xl text-on-surface-variant/30" style="font-variation-settings:'FILL' 0,'wght' 200">add_circle</span>
        <p class="text-2xs text-on-surface-variant/50">${DIR_LABEL[dir] ?? dir}</p>
      `;
    }

    cell.addEventListener("click", () => openModal(dir));
    grid.appendChild(cell);
  });
}

function renderTriggerFields() {
  if (!config) return;
  (document.getElementById("hold-ms") as HTMLInputElement).value = String(config.trigger.hold_ms);
  (document.getElementById("deadzone-px") as HTMLInputElement).value = String(config.trigger.deadzone_px);
  (document.getElementById("trigger-mode") as HTMLSelectElement).value = config.trigger.trigger_type;
  syncHoldFieldState();
}

// Toggle mode opens instantly, so the hold duration does not apply there.
function syncHoldFieldState() {
  const mode = (document.getElementById("trigger-mode") as HTMLSelectElement).value;
  const hold = document.getElementById("hold-ms") as HTMLInputElement;
  hold.disabled = mode === "toggle";
  hold.classList.toggle("opacity-40", hold.disabled);
}

function renderActivationSettings() {
  if (!config) return;
  (document.getElementById("activation-trigger-type") as HTMLSelectElement).value = config.activation_trigger_type;
  (document.getElementById("activation-mouse-combo") as HTMLSelectElement).value = config.activation_mouse_combo;
  (document.getElementById("activation-shortcut") as HTMLInputElement).value = humanizeShortcut(config.activation_shortcut);
  (document.getElementById("activation-shortcut-raw") as HTMLInputElement).value = normalizeShortcut(config.activation_shortcut);
  (document.getElementById("activation-modifier-mouse") as HTMLSelectElement).value = `${config.activation_modifier_mouse.modifier}:${config.activation_modifier_mouse.mouse_button}`;
  (document.getElementById("current-activation-display") as HTMLElement).textContent = formatActivationSummary(config);
  const dashboardTrigger = document.getElementById("dashboard-trigger-summary");
  if (dashboardTrigger) {
    dashboardTrigger.textContent = formatActivationSummary(config);
  }
  syncActivationSectionVisibility();
  setActivationError("");
  setRecordingState(false);
}

function renderSettingsPage() {
  if (!config) return;
  (document.getElementById("overlay-items") as HTMLSelectElement).value = String(config.overlay.items);
  (document.getElementById("radius-px") as HTMLInputElement).value = String(config.overlay.radius_px);
  (document.getElementById("show-labels") as HTMLInputElement).checked = config.overlay.show_labels;
  (document.getElementById("animation-speed") as HTMLSelectElement).value = config.overlay.animation_speed ?? "fast";
  (document.getElementById("hover-effects") as HTMLInputElement).checked = config.overlay.hover_effects ?? true;
  renderActivationSettings();
}

async function reloadConfigFromBackend(): Promise<void> {
  config = await invoke<AppConfig>("get_config");
  leaveGroup();
  renderGrid();
  renderActionsProfileSelect();
  renderTriggerFields();
  renderActivationSettings();
  renderSettingsPage();
  renderProfiles();
  renderDisabledApps();
  void renderDashboard();
}

function renderDisabledApps() {
  const list = document.getElementById("disabled-apps-list")!;
  list.innerHTML = "";
  if (!config?.disabled_apps.length) {
    list.innerHTML = `<div class="flex flex-col items-center justify-center py-10 text-center">
      <span class="material-symbols-outlined text-4xl text-on-surface-variant/30 mb-2" style="font-variation-settings:'FILL' 0,'wght' 200">verified_user</span>
      <p class="text-sm text-on-surface-variant">No disabled apps</p>
    </div>`;
    return;
  }
  config.disabled_apps.forEach((app, i) => {
    const row = document.createElement("div");
    row.className = "list-row grid grid-cols-12 gap-3 px-5 py-3 items-center group";
    row.innerHTML = `
      <div class="col-span-7 flex items-center gap-2">
        <span class="material-symbols-outlined text-lg text-error/70" style="font-variation-settings:'FILL' 0,'wght' 200">block</span>
        <span class="text-sm font-mono text-on-surface">${escapeHtml(app)}</span>
      </div>
      <div class="col-span-3">
        <span class="text-xs text-on-surface-variant/60">Disabled</span>
      </div>
      <div class="col-span-2 flex justify-end">
        <button data-index="${i}" class="btn-remove-app text-xs text-on-surface-variant hover:text-error opacity-0 group-hover:opacity-100 transition-all border border-transparent hover:border-error/30 px-2 py-1 rounded">Remove</button>
      </div>
    `;
    list.appendChild(row);
  });

  list.querySelectorAll(".btn-remove-app").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      const idx = parseInt((e.currentTarget as HTMLElement).dataset.index!, 10);
      if (!config) return;
      config.disabled_apps.splice(idx, 1);
      const saved = await saveConfig();
      if (saved) renderDisabledApps();
    });
  });
}

function openModal(dir: string) {
  editingDir = dir;
  const action = currentActions()[dir];
  const modal = document.getElementById("modal")!;
  (document.getElementById("modal-direction") as HTMLInputElement).value = dir;
  (document.getElementById("modal-title") as HTMLElement).textContent = `Edit — ${DIR_LABEL[dir] ?? dir}`;

  const typeEl = document.getElementById("modal-type") as HTMLSelectElement;
  const labelEl = document.getElementById("modal-label") as HTMLInputElement;
  const valueEl = document.getElementById("modal-value") as HTMLInputElement;

  const commandEl = document.getElementById("modal-command") as HTMLSelectElement;

  fillOptions(typeEl, { ...STEP_TYPES, sequence: "Multiple steps", ...(openGroupDir ? {} : { group: "Group" }) });
  fillOptions(commandEl, SYSTEM_COMMANDS);
  typeEl.value = action?.type ?? "open_url";
  // Another type would drop the actions of the group.
  typeEl.disabled = action?.type === "group" && Object.keys(action.actions).length > 0;
  labelEl.value = action?.label ?? "";
  const value = action && "value" in action ? action.value : "";
  valueEl.value = action?.type === "system" ? "" : value;
  if (action?.type === "system") commandEl.value = value;
  renderSteps(action?.type === "sequence" ? action.steps : [{ type: "open_app", value: "" }]);

  updateModalFields();
  modal.classList.remove("hidden");
  labelEl.focus();
}

/// Show the fields that the chosen action type needs.
function updateModalFields() {
  const type = (document.getElementById("modal-type") as HTMLSelectElement).value;
  const isPlain = type !== "system" && type !== "sequence" && type !== "group";
  document.getElementById("modal-value-field")!.classList.toggle("hidden", !isPlain);
  document.getElementById("modal-command-field")!.classList.toggle("hidden", type !== "system");
  document.getElementById("modal-steps-field")!.classList.toggle("hidden", type !== "sequence");
  const group = type === "group" ? editedGroup() : null;
  document.getElementById("modal-edit-group")!.classList.toggle("hidden", !group);
  const note = document.getElementById("modal-hint")!;
  note.textContent = modalNote(type, group);
  note.classList.toggle("hidden", !note.textContent);

  const hint = VALUE_HINT[type] ?? "";
  (document.getElementById("modal-value") as HTMLInputElement).placeholder = hint;
  const labels: Record<string, string> = {
    open_url: "URL", open_app: "Executable path",
    open_folder: "Folder path", hotkey: "Key combination (e.g. ctrl+c)",
    paste_text: "Text to paste",
  };
  document.getElementById("modal-value-label")!.textContent = labels[type] ?? "Value";
}

function modalNote(type: string, group: GroupAction | null): string {
  const pastes = type === "paste_text" || (type === "sequence" && readSteps().some((s) => s.type === "paste_text"));
  if (pastes) return PASTE_HINT;
  if (type !== "group") return "";
  if (!group) return "Opens a second wheel with its own actions. Save to add them.";
  const count = Object.keys(group.actions).length;
  if (!count) return "Opens a second wheel with its own actions. It has none yet.";
  return `Opens a second wheel with its own actions (${count} now). Clear the group to change its type.`;
}

/// The saved group in the slot that the modal edits, if there is one.
function editedGroup(): GroupAction | null {
  const action = editingDir ? currentActions()[editingDir] : undefined;
  return action?.type === "group" ? action : null;
}

/// The action described by the modal, or null after showing what is wrong with it.
function readModalAction(): ActionConfig | null {
  const type = (document.getElementById("modal-type") as HTMLSelectElement).value;
  const label = (document.getElementById("modal-label") as HTMLInputElement).value.trim();
  if (!label) {
    showToast("Label is required", true);
    return null;
  }
  if (type === "group") return { type, label, actions: editedGroup()?.actions ?? {} };
  if (type === "sequence") {
    const steps = readSteps();
    const stepError = validateSteps(steps);
    if (stepError) showToast(stepError, true);
    return stepError ? null : { type, label, steps };
  }
  const valueId = type === "system" ? "modal-command" : "modal-value";
  const value = (document.getElementById(valueId) as HTMLInputElement | HTMLSelectElement).value.trim();
  const valueError = validateActionValue(type, value);
  if (valueError) showToast(valueError, true);
  return valueError ? null : { type: type as ActionStep["type"], label, value };
}

async function saveModalAction(openGroupAfter: boolean) {
  if (!config || !editingDir) return;
  const dir = editingDir;
  const action = readModalAction();
  if (!action) return;
  const isNewGroup = action.type === "group" && !editedGroup();
  currentActions()[dir] = action;
  const saved = await saveConfig();
  if (saved) {
    closeModal();
    if (isNewGroup || openGroupAfter) return enterGroup(dir);
  }
  renderGrid();
}

/// Open the actions of the group in the modal, saving a changed label on the way.
function editGroupActions() {
  const group = editedGroup();
  if (!group || !editingDir) return;
  const dir = editingDir;
  if ((document.getElementById("modal-label") as HTMLInputElement).value.trim() !== group.label) {
    void saveModalAction(true);
    return;
  }
  closeModal();
  enterGroup(dir);
}

function closeModal() {
  document.getElementById("modal")!.classList.add("hidden");
  editingDir = null;
}

async function saveConfig(): Promise<boolean> {
  if (!config) return false;
  try {
    await invoke("save_config", { newConfig: config });
    showToast("Config saved");
    renderActivationSettings();
    // New sites are fetched in the background; pick their icons up shortly after.
    void refreshSiteIcons();
    setTimeout(() => void refreshSiteIcons(), 5000);
    return true;
  } catch (e) {
    showToast(String(e), true);
    await reloadConfigFromBackend();
    return false;
  }
}

function syncActivationSectionVisibility() {
  const triggerType = (document.getElementById("activation-trigger-type") as HTMLSelectElement).value as ActivationTriggerType;
  document.getElementById("activation-mouse-combo-group")!.classList.toggle("hidden", triggerType !== "mouse_combo");
  document.getElementById("activation-shortcut-group")!.classList.toggle("hidden", triggerType !== "keyboard_shortcut");
  document.getElementById("activation-modifier-mouse-group")!.classList.toggle("hidden", triggerType !== "modifier_mouse");
}

function setRecordingState(recording: boolean) {
  isRecordingShortcut = recording;
  const status = document.getElementById("shortcut-recording-status")!;
  const button = document.getElementById("btn-record-shortcut")!;
  button.textContent = recording ? "Listening..." : "Record Shortcut";
  status.textContent = recording ? "Press a key combination..." : "Capture a global shortcut with at least one modifier.";
  status.classList.toggle("text-primary", recording);
}

function applyActivationFormToConfig(): boolean {
  if (!config) return false;
  const triggerType = (document.getElementById("activation-trigger-type") as HTMLSelectElement).value as ActivationTriggerType;
  const shortcutRaw = (document.getElementById("activation-shortcut-raw") as HTMLInputElement).value;
  const normalizedShortcut = normalizeShortcut(shortcutRaw);
  const modifierMouse = (document.getElementById("activation-modifier-mouse") as HTMLSelectElement).value;

  const shortcutError = validateShortcut(normalizedShortcut, normalizeShortcut);
  if (triggerType === "keyboard_shortcut" && shortcutError) {
    setActivationError(shortcutError);
    return false;
  }

  const [modifier, mouse_button] = modifierMouse.split(":") as [ActivationModifierKey, ActivationMouseButton];
  config.activation_trigger_type = triggerType;
  config.activation_mouse_combo = (document.getElementById("activation-mouse-combo") as HTMLSelectElement).value as ActivationMouseCombo;
  config.activation_shortcut = normalizedShortcut || DEFAULT_ACTIVATION.activation_shortcut;
  config.activation_modifier_mouse = { modifier, mouse_button };
  setActivationError("");
  return true;
}

function resetActivationToDefault() {
  if (!config) return;
  config.activation_trigger_type = DEFAULT_ACTIVATION.activation_trigger_type;
  config.activation_shortcut = DEFAULT_ACTIVATION.activation_shortcut;
  config.activation_mouse_combo = DEFAULT_ACTIVATION.activation_mouse_combo;
  config.activation_modifier_mouse = { ...DEFAULT_ACTIVATION.activation_modifier_mouse };
  renderActivationSettings();
  showToast("Activation trigger reset to default");
}

function renderActionsProfileSelect() {
  const sel = document.getElementById("actions-profile") as HTMLSelectElement | null;
  if (!sel || !config) return;
  sel.innerHTML = "";
  const def = document.createElement("option");
  def.value = "default";
  def.textContent = "Default (all apps)";
  sel.appendChild(def);
  config.profiles.forEach((p, i) => {
    const opt = document.createElement("option");
    opt.value = String(i);
    opt.textContent = p.name || `Profile ${i + 1}`;
    sel.appendChild(opt);
  });
  if (activeProfileIndex !== null && activeProfileIndex >= config.profiles.length) {
    activeProfileIndex = null;
  }
  sel.value = activeProfileIndex === null ? "default" : String(activeProfileIndex);
}

function renderProfiles() {
  const list = document.getElementById("profiles-list");
  if (!list || !config) return;
  list.innerHTML = "";
  if (!config.profiles.length) {
    list.innerHTML = `<div class="flex flex-col items-center justify-center py-8 text-center">
      <span class="material-symbols-outlined text-3xl text-on-surface-variant/30 mb-2" style="font-variation-settings:'FILL' 0,'wght' 200">apps</span>
      <p class="text-sm text-on-surface-variant">No app profiles yet</p>
      <p class="text-2xs text-on-surface-variant/60 mt-1">Add a profile to override actions for specific apps</p>
    </div>`;
    return;
  }
  config.profiles.forEach((p, i) => {
    const actionCount = Object.keys(p.actions || {}).length;
    const apps = (p.match_apps || []).join(", ") || "no apps";
    const row = document.createElement("div");
    row.className = "list-row flex items-center justify-between px-5 py-3 group border-b border-white/5";
    row.innerHTML = `
      <div class="min-w-0 pr-3">
        <div class="flex items-center gap-2">
          <span class="material-symbols-outlined text-lg text-primary" style="font-variation-settings:'FILL' 0,'wght' 200">apps</span>
          <span class="text-sm font-semibold text-on-surface truncate">${escapeHtml(p.name || "Untitled")}</span>
        </div>
        <p class="text-2xs text-on-surface-variant mt-0.5 font-mono truncate">${escapeHtml(apps)} · ${actionCount} actions</p>
      </div>
      <div class="flex items-center gap-1 shrink-0">
        <button data-edit="${i}" class="btn-edit-profile text-xs text-on-surface-variant hover:text-primary border border-transparent hover:border-primary/30 px-2 py-1 rounded">Edit</button>
        <button data-remove="${i}" class="btn-remove-profile text-xs text-on-surface-variant hover:text-error border border-transparent hover:border-error/30 px-2 py-1 rounded opacity-0 group-hover:opacity-100 transition-all">Remove</button>
      </div>`;
    list.appendChild(row);
  });

  list.querySelectorAll(".btn-edit-profile").forEach((btn) => {
    btn.addEventListener("click", (e) =>
      openProfileModal(parseInt((e.currentTarget as HTMLElement).dataset.edit!, 10)));
  });
  list.querySelectorAll(".btn-remove-profile").forEach((btn) => {
    btn.addEventListener("click", (e) =>
      void removeProfile(parseInt((e.currentTarget as HTMLElement).dataset.remove!, 10)));
  });
}

function adjustActiveProfileAfterRemoval(removed: number) {
  if (activeProfileIndex === removed) {
    activeProfileIndex = null;
    leaveGroup();
  } else if (activeProfileIndex !== null && activeProfileIndex > removed) activeProfileIndex -= 1;
}

async function removeProfile(index: number) {
  if (!config) return;
  config.profiles.splice(index, 1);
  adjustActiveProfileAfterRemoval(index);
  const saved = await saveConfig();
  if (saved) {
    renderProfiles();
    renderActionsProfileSelect();
    renderGrid();
  }
}

function openProfileModal(index: number | null) {
  editingProfileIndex = index;
  const nameEl = document.getElementById("profile-name") as HTMLInputElement;
  const appsEl = document.getElementById("profile-apps") as HTMLInputElement;
  const title = document.getElementById("profile-modal-title")!;
  const delBtn = document.getElementById("profile-delete")!;
  if (index !== null && config) {
    const p = config.profiles[index];
    title.textContent = "Edit Profile";
    nameEl.value = p.name;
    appsEl.value = (p.match_apps || []).join(", ");
    delBtn.classList.remove("hidden");
  } else {
    title.textContent = "New Profile";
    nameEl.value = "";
    appsEl.value = "";
    delBtn.classList.add("hidden");
  }
  document.getElementById("profile-modal")!.classList.remove("hidden");
  nameEl.focus();
}

function closeProfileModal() {
  document.getElementById("profile-modal")!.classList.add("hidden");
  editingProfileIndex = null;
}

async function saveProfile() {
  if (!config) return;
  const name = (document.getElementById("profile-name") as HTMLInputElement).value.trim();
  const appsRaw = (document.getElementById("profile-apps") as HTMLInputElement).value;
  if (!name) {
    showToast("Profile name is required", true);
    return;
  }
  const match_apps = appsRaw
    .split(",")
    .map((s) => s.trim().toLowerCase())
    .filter(Boolean);

  if (editingProfileIndex !== null) {
    const p = config.profiles[editingProfileIndex];
    p.name = name;
    p.match_apps = match_apps;
  } else {
    config.profiles.push({ name, match_apps, actions: {} });
  }
  const saved = await saveConfig();
  if (saved) {
    closeProfileModal();
    renderProfiles();
    renderActionsProfileSelect();
    renderGroupPath(); // it names the profile
  }
}

function parseExeList(raw: string): string[] {
  return raw
    .split(",")
    .map((s) => s.trim().toLowerCase())
    .filter(Boolean);
}

function updatePickerCount() {
  const el = document.getElementById("app-picker-count");
  if (el) el.textContent = pickerSelected.size ? `${pickerSelected.size} selected` : "";
}

function renderPickerList() {
  const list = document.getElementById("app-picker-list");
  if (!list) return;
  const q = (document.getElementById("app-picker-search") as HTMLInputElement).value.trim().toLowerCase();
  const filtered = pickerApps.filter(
    (a) => !q || a.exe.includes(q) || a.title.toLowerCase().includes(q),
  );
  list.innerHTML = "";
  if (!filtered.length) {
    list.innerHTML = `<p class="text-sm text-on-surface-variant text-center py-8">No matching apps</p>`;
    updatePickerCount();
    return;
  }
  filtered.forEach((a) => {
    const selected = pickerSelected.has(a.exe);
    const row = document.createElement("button");
    row.type = "button";
    row.className = `w-full flex items-center gap-3 px-3 py-2 rounded text-left transition-colors ${
      selected ? "bg-primary/10 border border-primary/40" : "border border-transparent hover:bg-white/5"
    }`;
    row.innerHTML = `
      <span class="material-symbols-outlined text-lg ${selected ? "text-primary" : "text-on-surface-variant/40"}" style="font-variation-settings:'FILL' 0,'wght' 200">${selected ? "check_circle" : "radio_button_unchecked"}</span>
      <span class="min-w-0 flex-1">
        <span class="block text-sm text-on-surface truncate">${escapeHtml(a.title || a.exe)}</span>
        <span class="block text-2xs text-on-surface-variant font-mono truncate">${escapeHtml(a.exe)}</span>
      </span>`;
    row.addEventListener("click", () => {
      if (pickerSelected.has(a.exe)) pickerSelected.delete(a.exe);
      else pickerSelected.add(a.exe);
      renderPickerList();
    });
    list.appendChild(row);
  });
  updatePickerCount();
}

async function openAppPicker(targetInputId: string) {
  pickerTargetInputId = targetInputId;
  const input = document.getElementById(targetInputId) as HTMLInputElement | null;
  pickerSelected = new Set(input ? parseExeList(input.value) : []);
  (document.getElementById("app-picker-search") as HTMLInputElement).value = "";
  document.getElementById("app-picker-modal")!.classList.remove("hidden");
  const list = document.getElementById("app-picker-list")!;
  list.innerHTML = `<p class="text-sm text-on-surface-variant text-center py-8">Loading running apps…</p>`;
  try {
    pickerApps = await invoke<RunningApp[]>("list_running_apps");
  } catch (e) {
    pickerApps = [];
    showToast("Could not list running apps: " + String(e), true);
  }
  renderPickerList();
}

function closeAppPicker() {
  document.getElementById("app-picker-modal")!.classList.add("hidden");
}

function applyAppPicker() {
  const input = document.getElementById(pickerTargetInputId) as HTMLInputElement | null;
  if (!input) return closeAppPicker();
  // Preserve manually-typed entries for apps that are not currently running
  // (and thus not shown in the picker); replace the listed ones with the selection.
  const listedExes = new Set(pickerApps.map((a) => a.exe));
  const preserved = parseExeList(input.value).filter((e) => !listedExes.has(e));
  const result = Array.from(new Set([...preserved, ...pickerSelected]));
  input.value = result.join(", ");
  closeAppPicker();
}

// Cards ease in when the visible action set changes, not on every re-render.
let gridEntranceTimer: number | undefined;

function playGridEntrance() {
  const grid = document.getElementById("radial-grid")!;
  window.clearTimeout(gridEntranceTimer);
  grid.classList.add("entering");
  gridEntranceTimer = window.setTimeout(() => grid.classList.remove("entering"), 450);
}

function setupNavPill() {
  const items = document.getElementById("nav-items")!;
  const pill = document.createElement("div");
  pill.className = "nav-pill";
  items.append(pill);
  const place = () => {
    const active = items.querySelector<HTMLElement>(".nav-item.active");
    if (!active) return;
    pill.style.height = `${active.offsetHeight}px`;
    pill.style.transform = `translateY(${active.offsetTop}px)`;
  };
  new MutationObserver(place).observe(items, { subtree: true, attributeFilter: ["class"] });
  // Tailwind and the fonts load late and change the row heights.
  const rows = new ResizeObserver(place);
  items.querySelectorAll(".nav-item").forEach((el) => rows.observe(el));
}

function navigateTo(page: string) {
  document.querySelectorAll("[id^='page-']").forEach((el) => el.classList.add("hidden"));
  document.getElementById(`page-${page}`)?.classList.remove("hidden");
  document.querySelectorAll("[data-page]").forEach((el) => {
    el.classList.toggle("active", (el as HTMLElement).dataset.page === page);
    el.classList.toggle("text-primary", (el as HTMLElement).dataset.page === page);
    el.classList.toggle("text-on-surface-variant", (el as HTMLElement).dataset.page !== page);
  });
  if (page === "profiles") {
    renderProfiles();
    renderDisabledApps();
  }
  if (page === "actions") playGridEntrance();
  if (page === "settings") renderSettingsPage();
  if (page === "dashboard") void renderDashboard();
}

// ── Dashboard real data ──────────────────────────────────────────────────────
let hookStatusRetry: number | undefined;

async function renderDashboard() {
  window.clearTimeout(hookStatusRetry);
  try {
    const status = await invoke<SystemStatus>("get_system_status");

    // Hook status dot
    const dot = document.getElementById("hook-status-dot");
    const dotText = document.getElementById("hook-status-text");
    if (dot && dotText) {
      if (status.hook_active && status.hook_enabled) {
        dot.className = "w-2 h-2 rounded-full bg-green-400 shadow-[0_0_6px_rgba(74,222,128,0.6)]";
        dotText.textContent = "Hook active";
      } else if (status.hook_active && !status.hook_enabled) {
        dot.className = "w-2 h-2 rounded-full bg-amber-400 shadow-[0_0_6px_rgba(251,191,36,0.6)]";
        dotText.textContent = "Paused";
      } else {
        dot.className = "w-2 h-2 rounded-full bg-red-400 shadow-[0_0_6px_rgba(248,113,113,0.6)]";
        dotText.textContent = "Hook inactive";
        // This window can load before the hook is installed, so ask again.
        window.clearTimeout(hookStatusRetry);
        hookStatusRetry = window.setTimeout(() => void renderDashboard(), 1000);
      }
    }

    // Dashboard stats
    const triggerEl = document.getElementById("dashboard-trigger-summary");
    if (triggerEl) triggerEl.textContent = status.activation_summary;

    const actionCountEl = document.getElementById("dashboard-action-count");
    if (actionCountEl) actionCountEl.textContent = String(status.action_count);

    const itemsEl = document.getElementById("dashboard-overlay-items");
    if (itemsEl) itemsEl.textContent = `${status.overlay_items} directions`;

    const radiusEl = document.getElementById("dashboard-radius-px");
    if (radiusEl) radiusEl.textContent = `${status.radius_px}px`;

    const labelsEl = document.getElementById("dashboard-show-labels");
    if (labelsEl) labelsEl.textContent = status.show_labels ? "Visible" : "Hidden";

  } catch (e) {
    // Silently fail — backend might not be ready yet
  }
}

// ── Add-app modal (replaces window.prompt) ───────────────────────────────────
let addAppRunning: RunningApp[] = [];

async function showAddAppModal() {
  const modal = document.getElementById("add-app-modal")!;
  const input = document.getElementById("add-app-input") as HTMLInputElement;
  input.value = "";
  modal.classList.remove("hidden");
  input.focus();
  addAppRunning = [];
  renderAddAppRunning("Loading running apps…");
  try {
    addAppRunning = await invoke<RunningApp[]>("list_running_apps");
  } catch (e) {
    showToast("Could not list running apps: " + String(e), true);
  }
  renderAddAppRunning();
}

// Running apps under the Disable Application input: click a row to add it.
// Built with textContent: window titles are untrusted text.
function renderAddAppRunning(message?: string) {
  const list = document.getElementById("add-app-running")!;
  list.replaceChildren();
  const note = (text: string) => {
    const p = document.createElement("p");
    p.className = "text-xs text-on-surface-variant text-center py-4";
    p.textContent = text;
    list.appendChild(p);
  };
  if (message) return note(message);
  const filter = (document.getElementById("add-app-input") as HTMLInputElement).value.trim().toLowerCase();
  const apps = addAppRunning.filter(
    (a) => !filter || a.exe.includes(filter) || a.title.toLowerCase().includes(filter),
  );
  if (!apps.length) return note(addAppRunning.length ? "No running app matches" : "No running apps found");
  const disabled = new Set(config?.disabled_apps ?? []);
  apps.forEach((app) => {
    const already = disabled.has(app.exe);
    const row = document.createElement("button");
    row.type = "button";
    row.disabled = already;
    row.className =
      "w-full text-left px-3 py-2 flex flex-col gap-0.5 transition-colors " +
      (already ? "opacity-40 cursor-default" : "hover:bg-white/5");
    const exe = document.createElement("span");
    exe.className = "text-sm font-mono text-on-surface";
    exe.textContent = already ? `${app.exe} · disabled` : app.exe;
    const title = document.createElement("span");
    title.className = "text-2xs text-on-surface-variant truncate";
    title.textContent = app.title;
    row.append(exe, title);
    if (!already) {
      row.addEventListener("click", () => {
        (document.getElementById("add-app-input") as HTMLInputElement).value = app.exe;
        void commitAddApp();
      });
    }
    list.appendChild(row);
  });
}

function hideAddAppModal() {
  document.getElementById("add-app-modal")!.classList.add("hidden");
}

async function commitAddApp() {
  const input = document.getElementById("add-app-input") as HTMLInputElement;
  const exe = input.value.trim().toLowerCase();
  hideAddAppModal();
  if (!exe || !config) return;
  if (!exe.endsWith(".exe")) {
    showToast("Executable name must end with .exe", true);
    return;
  }
  if (config.disabled_apps.includes(exe)) {
    showToast(`${exe} is already in the list`, true);
    return;
  }
  config.disabled_apps.push(exe);
  const saved = await saveConfig();
  if (saved) renderDisabledApps();
}

// ── URL / value validator for action modal ──────────────────────────────────
async function init() {
  enhanceSelects();
  setupNavPill();
  try {
    config = await invoke<AppConfig>("get_config");
    renderGrid();
    renderActionsProfileSelect();
    renderTriggerFields();
    renderSettingsPage();
    void renderDashboard(); // Load real dashboard data on startup
    void refreshSiteIcons();
  } catch (e) {
    showToast("Failed to load config: " + String(e), true);
  }

  const win = getCurrentWindow();
  document.getElementById("btn-minimize")?.addEventListener("click", () => win.minimize());
  document.getElementById("btn-close")?.addEventListener("click", () => win.close());
  document.getElementById("btn-zoom")?.addEventListener("click", () => win.toggleMaximize());

  document.querySelectorAll("[data-page]").forEach((el) => {
    el.addEventListener("click", () => navigateTo((el as HTMLElement).dataset.page!));
  });

  document.getElementById("btn-save")?.addEventListener("click", async () => {
    if (!config) return;
    const holdMs = parseInt((document.getElementById("hold-ms") as HTMLInputElement).value, 10);
    const deadzonePx = parseFloat((document.getElementById("deadzone-px") as HTMLInputElement).value);
    if (isNaN(holdMs) || holdMs < 50 || holdMs > 2000) {
      showToast("Hold duration must be between 50 and 2000 ms", true);
      return;
    }
    if (isNaN(deadzonePx) || deadzonePx < 0 || deadzonePx > 200) {
      showToast("Deadzone must be between 0 and 200 px", true);
      return;
    }
    config.trigger.hold_ms = holdMs;
    config.trigger.deadzone_px = deadzonePx;
    config.trigger.trigger_type = (document.getElementById("trigger-mode") as HTMLSelectElement).value;
    await saveConfig();
  });

  document.getElementById("activation-trigger-type")?.addEventListener("change", () => {
    syncActivationSectionVisibility();
    setActivationError("");
  });

  document.getElementById("activation-shortcut")?.addEventListener("focus", () => {
    (document.getElementById("activation-shortcut") as HTMLInputElement).blur();
  });

  document.getElementById("btn-record-shortcut")?.addEventListener("click", () => {
    setActivationError("");
    setRecordingState(true);
  });

  document.getElementById("btn-reset-activation")?.addEventListener("click", resetActivationToDefault);

  document.getElementById("btn-save-settings")?.addEventListener("click", async () => {
    if (!config) return;
    const radiusPx = parseFloat((document.getElementById("radius-px") as HTMLInputElement).value);
    if (isNaN(radiusPx) || radiusPx < 40 || radiusPx > 300) {
      showToast("Radius must be between 40 and 300 px", true);
      return;
    }
    config.overlay.items = parseInt((document.getElementById("overlay-items") as HTMLSelectElement).value, 10) as 4 | 8;
    config.overlay.radius_px = radiusPx;
    config.overlay.show_labels = (document.getElementById("show-labels") as HTMLInputElement).checked;
    config.overlay.animation_speed = (document.getElementById("animation-speed") as HTMLSelectElement).value as "off" | "fast" | "normal" | "slow";
    config.overlay.hover_effects = (document.getElementById("hover-effects") as HTMLInputElement).checked;
    if (!applyActivationFormToConfig()) return;
    const saved = await saveConfig();
    if (saved) {
      void renderDashboard(); // Refresh dashboard after settings change
    }
  });

  document.getElementById("btn-open-config")?.addEventListener("click", () => {
    invoke("open_config_path").catch((e) => showToast(String(e), true));
  });

  // Export the current config as a downloadable JSON file (webview download).
  document.getElementById("btn-export-config")?.addEventListener("click", () => {
    if (!config) return;
    try {
      const json = JSON.stringify(config, null, 2);
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "orbit-config.json";
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      showToast("Config exported");
    } catch (e) {
      showToast("Export failed: " + String(e), true);
    }
  });

  // Import a config JSON file. On failure the current config stays in use.
  const importInput = document.getElementById("import-file-input") as HTMLInputElement | null;
  document.getElementById("btn-import-config")?.addEventListener("click", () => importInput?.click());
  importInput?.addEventListener("change", async () => {
    const file = importInput.files?.[0];
    importInput.value = ""; // allow re-selecting the same file later
    if (!file) return;
    try {
      const parsed = JSON.parse(await file.text()) as AppConfig;
      // Validated and saved by the backend before anything here uses it.
      await invoke("save_config", { newConfig: parsed });
      activeProfileIndex = null;
      await reloadConfigFromBackend();
      showToast("Config imported");
      void refreshSiteIcons();
    } catch (e) {
      showToast("Invalid config file: " + String(e), true);
    }
  });

  document.getElementById("group-path-set")?.addEventListener("click", backToActionSet);
  document.getElementById("modal-type")?.addEventListener("change", updateModalFields);
  document.getElementById("modal-steps")?.addEventListener("change", updateModalFields);
  document.getElementById("modal-add-step")?.addEventListener("click", () => {
    const row = addStep();
    const list = row.parentElement!;
    list.scrollTop = list.scrollHeight;
    row.querySelector("input")?.focus();
  });
  document.getElementById("modal-edit-group")?.addEventListener("click", editGroupActions);
  document.getElementById("modal-cancel")?.addEventListener("click", closeModal);
  document.getElementById("modal")?.addEventListener("click", (e) => {
    if (e.target === document.getElementById("modal")) closeModal();
  });

  document.getElementById("modal-clear")?.addEventListener("click", async () => {
    if (!config || !editingDir) return;
    const dir = editingDir;
    delete currentActions()[dir];
    const saved = await saveConfig();
    if (saved) {
      closeModal();
    }
    renderGrid();
  });

  document.getElementById("modal-save")?.addEventListener("click", () => void saveModalAction(false));

  // Add-app: use inline modal instead of window.prompt()
  document.getElementById("btn-add-app")?.addEventListener("click", showAddAppModal);
  document.getElementById("add-app-cancel")?.addEventListener("click", hideAddAppModal);
  document.getElementById("add-app-confirm")?.addEventListener("click", () => void commitAddApp());
  document.getElementById("add-app-modal")?.addEventListener("click", (e) => {
    if (e.target === document.getElementById("add-app-modal")) hideAddAppModal();
  });
  document.getElementById("add-app-input")?.addEventListener("input", () => renderAddAppRunning());
  document.getElementById("trigger-mode")?.addEventListener("change", syncHoldFieldState);
  document.getElementById("add-app-input")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") void commitAddApp();
    if (e.key === "Escape") hideAddAppModal();
  });

  // App profiles
  document.getElementById("actions-profile")?.addEventListener("change", (e) => {
    const v = (e.target as HTMLSelectElement).value;
    activeProfileIndex = v === "default" ? null : parseInt(v, 10);
    leaveGroup();
    renderGrid();
    playGridEntrance();
  });
  document.getElementById("btn-add-profile")?.addEventListener("click", () => openProfileModal(null));
  document.getElementById("profile-cancel")?.addEventListener("click", closeProfileModal);
  document.getElementById("profile-save")?.addEventListener("click", () => void saveProfile());
  document.getElementById("profile-delete")?.addEventListener("click", () => {
    if (editingProfileIndex === null) return;
    const idx = editingProfileIndex;
    closeProfileModal();
    void removeProfile(idx);
  });
  document.getElementById("profile-modal")?.addEventListener("click", (e) => {
    if (e.target === document.getElementById("profile-modal")) closeProfileModal();
  });
  document.getElementById("profile-name")?.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeProfileModal();
  });
  // Running-apps picker
  document.getElementById("btn-pick-apps")?.addEventListener("click", () => void openAppPicker("profile-apps"));
  document.getElementById("app-picker-cancel")?.addEventListener("click", closeAppPicker);
  document.getElementById("app-picker-add")?.addEventListener("click", applyAppPicker);
  document.getElementById("app-picker-refresh")?.addEventListener("click", () => void openAppPicker(pickerTargetInputId));
  document.getElementById("app-picker-search")?.addEventListener("input", renderPickerList);
  document.getElementById("app-picker-modal")?.addEventListener("click", (e) => {
    if (e.target === document.getElementById("app-picker-modal")) closeAppPicker();
  });

  window.addEventListener("keydown", (event) => {
    if (!isRecordingShortcut) return;
    event.preventDefault();
    event.stopPropagation();
    const shortcut = shortcutFromKeyboardEvent(event);
    if (!shortcut || !shortcut.includes("+")) return;
    const error = validateShortcut(shortcut, normalizeShortcut);
    if (error) {
      setActivationError(error);
      return;
    }
    (document.getElementById("activation-shortcut-raw") as HTMLInputElement).value = shortcut;
    (document.getElementById("activation-shortcut") as HTMLInputElement).value = humanizeShortcut(shortcut);
    setRecordingState(false);
    setActivationError("");
  }, true);
}

void init();
