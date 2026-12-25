// Pure view model for the overlay's center hub. The hub is display-only: the
// center zone is still the cancel zone, it just shows what release would do.

export interface PreviewSource {
  label: string;
  icon: string;
  action_type: string;
  detail: string;
  /** Cached site files (open_url only); absent until fetched. */
  favicon?: string | null;
  image?: string | null;
}

export type HubView =
  | { mode: "idle" }
  | {
      mode: "preview";
      icon: string;
      label: string;
      detail: string;
      keys: string[];
      favicon: string | null;
      image: string | null;
    };

function toKeyChips(hotkey: string): string[] {
  return hotkey
    .split("+")
    .map((key) => key.trim())
    .filter((key) => key.length > 0)
    .map((key) => key.charAt(0).toUpperCase() + key.slice(1));
}

export function hubViewFor(item: PreviewSource | null): HubView {
  if (!item) {
    return { mode: "idle" };
  }
  const base = {
    mode: "preview" as const,
    icon: item.icon,
    label: item.label,
    favicon: item.favicon ?? null,
    image: item.image ?? null,
  };
  if (item.action_type === "hotkey") {
    return { ...base, detail: "", keys: toKeyChips(item.detail) };
  }
  if (item.action_type === "paste_text") {
    return { ...base, detail: "Paste text", keys: [] };
  }
  return { ...base, detail: item.detail, keys: [] };
}

export interface HubIdleView {
  icon: "close" | "back";
  title: string;
  hint: string;
}

/** What the centre does while no slot is selected. */
export function hubIdleViewFor(wheel: { toggle_mode?: boolean; group_label?: string | null }): HubIdleView {
  if (wheel.group_label) {
    return { icon: "back", title: wheel.group_label, hint: wheel.toggle_mode ? "Click to go back" : "Rest to go back" };
  }
  return { icon: "close", title: "", hint: wheel.toggle_mode ? "Click to close" : "Release to cancel" };
}
