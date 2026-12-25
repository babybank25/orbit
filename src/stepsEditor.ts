// The rows of the "Multiple steps" action. The DOM holds the state: each row has a
// type select, a value input and a command select, and shows the one its type needs.
import { MAX_SEQUENCE_STEPS, STEP_TYPES, SYSTEM_COMMANDS, VALUE_HINT, type ActionStep } from "./actionTypes";
import { enhanceSelects } from "./iosSelect";

const REMOVE_ICON =
  '<svg viewBox="0 0 12 12" class="w-3 h-3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M3 3l6 6M9 3l-6 6"/></svg>';

export function fillOptions(select: HTMLSelectElement, options: Record<string, string>) {
  select.replaceChildren(...Object.entries(options).map(([value, text]) => new Option(text, value)));
}

export function renderSteps(steps: ActionStep[]) {
  stepList().replaceChildren();
  steps.forEach(addStep);
}

export function addStep(step: ActionStep = { type: "open_app", value: "" }) {
  const row = document.createElement("div");
  row.className = "flex items-center gap-2";
  row.innerHTML = `
    <span class="step-number w-4 shrink-0 text-2xs text-on-surface-variant text-right"></span>
    <div class="w-[166px] shrink-0"><select class="step-type w-full" title="Step type"></select></div>
    <div class="flex-1 min-w-0">
      <input type="text" aria-label="Step value" class="step-value w-full bg-surface-container border border-white/10 rounded px-3 py-1.5 text-[13px] leading-5 text-on-surface placeholder-on-surface-variant/40 font-mono focus:outline-none focus:border-primary/50"/>
      <div class="step-command"><select class="w-full" title="System command"></select></div>
    </div>
    <button type="button" title="Remove step" aria-label="Remove step" class="step-remove shrink-0 p-2 rounded text-on-surface-variant hover:text-error disabled:opacity-30 transition-colors">${REMOVE_ICON}</button>
  `;
  const { type, input, command } = controls(row);
  fillOptions(type, STEP_TYPES);
  fillOptions(command, SYSTEM_COMMANDS);
  type.value = step.type;
  if (step.type === "system") command.value = step.value;
  else input.value = step.value;

  const showValueControl = () => {
    const isSystem = type.value === "system";
    input.classList.toggle("hidden", isSystem);
    input.placeholder = VALUE_HINT[type.value] ?? "";
    row.querySelector(".step-command")!.classList.toggle("hidden", !isSystem);
  };
  type.addEventListener("change", showValueControl);
  showValueControl();
  row.querySelector(".step-remove")!.addEventListener("click", () => {
    row.remove();
    syncRows();
    // Removing a row edits the list like a type change does (the hint below depends on both).
    stepList().dispatchEvent(new Event("change"));
  });

  stepList().append(row);
  enhanceSelects(row);
  syncRows();
  return row;
}

export function readSteps(): ActionStep[] {
  return rows().map((row) => {
    const { type, input, command } = controls(row);
    const value = type.value === "system" ? command.value : input.value.trim();
    return { type: type.value, value } as ActionStep;
  });
}

function stepList(): HTMLElement {
  return document.getElementById("modal-steps")!;
}

function rows(): HTMLElement[] {
  return Array.from(stepList().children) as HTMLElement[];
}

function controls(row: HTMLElement) {
  return {
    type: row.querySelector<HTMLSelectElement>(".step-type")!,
    input: row.querySelector<HTMLInputElement>(".step-value")!,
    command: row.querySelector<HTMLSelectElement>(".step-command select")!,
  };
}

// A sequence keeps 1 to MAX_SEQUENCE_STEPS steps, so the buttons stop at both ends.
function syncRows() {
  const all = rows();
  all.forEach((row, i) => {
    row.querySelector(".step-number")!.textContent = String(i + 1);
    row.querySelector<HTMLButtonElement>(".step-remove")!.disabled = all.length === 1;
  });
  (document.getElementById("modal-add-step") as HTMLButtonElement).disabled = all.length >= MAX_SEQUENCE_STEPS;
}
