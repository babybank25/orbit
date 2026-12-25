// The action types the settings window can edit. The names mirror ActionConfig and
// SystemCommand in src-tauri/src/config/model.rs (tests/actionTypes.test.mjs checks that).

/// One thing to do: what a wheel slot runs, or one step of a sequence.
export interface ActionStep {
  type: "open_url" | "open_app" | "open_folder" | "hotkey" | "paste_text" | "system";
  value: string;
}

export type ActionConfig =
  | (ActionStep & { label: string })
  | { type: "sequence"; label: string; steps: ActionStep[] }
  | GroupAction;

export interface GroupAction {
  type: "group";
  label: string;
  actions: Record<string, ActionConfig>;
}

export const MAX_SEQUENCE_STEPS = 10;

export const STEP_TYPES: Record<string, string> = {
  open_url: "Open URL",
  open_app: "Open App",
  open_folder: "Open Folder",
  hotkey: "Hotkey",
  paste_text: "Paste Text",
  system: "System command",
};

export const SYSTEM_COMMANDS: Record<string, string> = {
  volume_up: "Volume up (10%)",
  volume_down: "Volume down (10%)",
  volume_mute: "Mute or unmute",
  media_play_pause: "Play or pause",
  media_next: "Next track",
  media_previous: "Previous track",
  screenshot: "Screenshot",
  lock_screen: "Lock screen",
};

export const VALUE_HINT: Record<string, string> = {
  open_url: "https://example.com",
  open_app: "notepad.exe",
  open_folder: "%USERPROFILE%\\Downloads",
  hotkey: "ctrl+c",
  paste_text: "your text here",
};

export const PASTE_HINT = "{date}, {time} and {clipboard} are filled in when the text is pasted.";
