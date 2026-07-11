const MODIFIER_ORDER = ["ctrl", "alt", "shift", "meta"];

export function normalizeShortcut(raw: string): string {
  const tokens = raw
    .split("+")
    .map((part) => part.trim().toLowerCase())
    .filter(Boolean);
  const seen = new Set<string>();
  const modifiers: string[] = [];
  let key = "";
  for (const token of tokens) {
    if (seen.has(token)) continue;
    seen.add(token);
    if (MODIFIER_ORDER.includes(token) || token === "win") {
      modifiers.push(token === "meta" ? "win" : token);
    } else if (!key) {
      key = token;
    }
  }
  modifiers.sort((a, b) => MODIFIER_ORDER.indexOf(a === "win" ? "meta" : a) - MODIFIER_ORDER.indexOf(b === "win" ? "meta" : b));
  return [...modifiers, key].filter(Boolean).join("+");
}

export function humanizeShortcut(raw: string): string {
  if (!raw) return "Not configured";
  return normalizeShortcut(raw)
    .split("+")
    .filter(Boolean)
    .map((token) => {
      switch (token) {
        case "ctrl": return "Ctrl";
        case "alt": return "Alt";
        case "shift": return "Shift";
        case "win": return "Win";
        case "space": return "Space";
        case "enter": return "Enter";
        case "escape":
        case "esc": return "Esc";
        case "tab": return "Tab";
        case "pageup": return "Page Up";
        case "pagedown": return "Page Down";
        default: return token.length === 1 ? token.toUpperCase() : token.toUpperCase();
      }
    })
    .join(" + ");
}

interface ShortcutKeyboardEventLike {
  altKey: boolean;
  ctrlKey: boolean;
  key: string;
  metaKey: boolean;
  shiftKey: boolean;
}

export function shortcutFromKeyboardEvent(event: ShortcutKeyboardEventLike): string {
  const modifiers: string[] = [];
  if (event.ctrlKey) modifiers.push("ctrl");
  if (event.altKey) modifiers.push("alt");
  if (event.shiftKey) modifiers.push("shift");
  if (event.metaKey) modifiers.push("win");

  const key = event.key.toLowerCase();
  if (["control", "alt", "shift", "meta"].includes(key)) {
    return normalizeShortcut(modifiers.join("+"));
  }

  const mappedKey = (() => {
    if (key === " ") return "space";
    if (key === "escape") return "esc";
    if (key === "arrowleft") return "left";
    if (key === "arrowright") return "right";
    if (key === "arrowup") return "up";
    if (key === "arrowdown") return "down";
    if (key === "pageup") return "pageup";
    if (key === "pagedown") return "pagedown";
    return key;
  })();

  return normalizeShortcut([...modifiers, mappedKey].join("+"));
}
