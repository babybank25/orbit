const RESERVED_SHORTCUTS = new Set(["ctrl+alt+delete", "alt+tab", "win+l", "ctrl+shift+esc"]);
const DISALLOWED_PLAIN_KEYS = new Set(["a", "space", "enter", "tab"]);
const SUPPORTED_SHORTCUT_KEYS = new Set([
  "space",
  "tab",
  "enter",
  "escape",
  "esc",
  "backspace",
  "delete",
  "left",
  "right",
  "up",
  "down",
  "home",
  "end",
  "pageup",
  "pagedown",
  "insert",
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

export function validateShortcut(shortcut: string, normalize: (raw: string) => string): string | null {
  const normalized = normalize(shortcut);
  if (!normalized) return "Shortcut cannot be empty";
  if (RESERVED_SHORTCUTS.has(normalized)) return "This shortcut is reserved by the system";

  const tokens = normalized.split("+").filter(Boolean);
  const modifiers = tokens.filter((token) => ["ctrl", "alt", "shift", "win"].includes(token));
  const keyTokens = tokens.filter((token) => !["ctrl", "alt", "shift", "win"].includes(token));

  if (new Set(tokens).size !== tokens.length) return "Shortcut contains duplicate keys";
  if (keyTokens.length !== 1) return "Shortcut must contain exactly one main key";
  if (modifiers.length === 0) {
    if (DISALLOWED_PLAIN_KEYS.has(keyTokens[0])) {
      return "Frequently typed keys require a modifier";
    }
    return "Shortcut must include at least one modifier";
  }
  if (modifiers.includes("win")) return "Windows key shortcuts are reserved";

  const [mainKey] = keyTokens;
  if (mainKey.length === 1 && /^[a-z0-9]$/i.test(mainKey)) {
    return null;
  }
  if (SUPPORTED_SHORTCUT_KEYS.has(mainKey)) {
    return null;
  }
  return "Shortcut key is not supported";
}
