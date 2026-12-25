const HOTKEY_MODIFIERS = new Set(["ctrl", "alt", "shift", "win"]);
const HOTKEY_SPECIAL_KEYS = new Set([
  "space",
  "tab",
  "enter",
  "escape",
  "esc",
  "backspace",
  "delete",
  "home",
  "end",
  "pageup",
  "pagedown",
  "insert",
  "left",
  "right",
  "up",
  "down",
  "f1",
  "f2",
  "f3",
  "f4",
  "f5",
  "f6",
  "f7",
  "f8",
  "f9",
  "f10",
  "f11",
  "f12",
]);

function validateHotkeyActionValue(value: string): string | null {
  const tokens = value
    .split("+")
    .map((part) => part.trim().toLowerCase())
    .filter(Boolean);

  if (tokens.length === 0) {
    return "Hotkey cannot be empty";
  }

  let mainKey: string | null = null;
  for (const token of tokens) {
    if (HOTKEY_MODIFIERS.has(token)) {
      continue;
    }
    if (mainKey) {
      return "Hotkey must contain exactly one main key";
    }
    mainKey = token;
  }

  if (!mainKey) {
    return "Hotkey must contain a main key";
  }

  if (mainKey.length === 1 && /^[a-z0-9]$/i.test(mainKey)) {
    return null;
  }

  if (HOTKEY_SPECIAL_KEYS.has(mainKey)) {
    return null;
  }

  return `Unsupported hotkey key: ${mainKey}`;
}

export function validateActionValue(type: string, value: string): string | null {
  if (!value) return "Value cannot be empty";
  if (type === "open_url") {
    try {
      const url = new URL(value);
      if (!url.protocol.startsWith("http")) {
        return "URL must start with http:// or https://";
      }
    } catch {
      return "Invalid URL — must start with https:// or http://";
    }
  }
  if (type === "hotkey") {
    return validateHotkeyActionValue(value);
  }
  return null;
}

/// The first problem in the steps of a sequence, with the number of its step.
export function validateSteps(steps: { type: string; value: string }[]): string | null {
  for (const [i, step] of steps.entries()) {
    const error = validateActionValue(step.type, step.value);
    if (error) return `Step ${i + 1}: ${error}`;
  }
  return null;
}
