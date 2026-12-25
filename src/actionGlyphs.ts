import { escapeHtml } from "./htmlEscape";

// Glyphs for the action types that the bundled Material Symbols subset does not
// cover, drawn on a 24px grid. System commands use their config value as the name.
const STROKES: Record<string, string> = {
  volume_up: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11"/>',
  volume_down: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.2 4.2 0 0 1 0 6"/>',
  volume_mute: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM16 9.5l5 5M21 9.5l-5 5"/>',
  media_play_pause: '<path d="M4.5 6v12l8.5-6zM16.5 6.5v11M20 6.5v11"/>',
  media_next: '<path d="M5.5 6v12l9.5-6zM18.5 6v12"/>',
  media_previous: '<path d="M18.5 6v12L9 12zM5.5 6v12"/>',
  screenshot: '<path d="M4 8.5V5.5A1.5 1.5 0 0 1 5.5 4h3M15.5 4h3A1.5 1.5 0 0 1 20 5.5v3M20 15.5v3a1.5 1.5 0 0 1-1.5 1.5h-3M8.5 20h-3A1.5 1.5 0 0 1 4 18.5v-3"/><circle cx="12" cy="12" r="3"/>',
  lock_screen: '<rect x="5.5" y="10.5" width="13" height="9.5" rx="2"/><path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5M12 14.5v1.8"/>',
  sequence: '<path d="M4 6.5h10M4 12h10M4 17.5h6M15 13.5v7l5.5-3.5z"/>',
  back: '<path d="M14.5 6l-6 6 6 6"/>',
  group: '<circle cx="12" cy="12" r="2.2"/><circle cx="12" cy="4.8" r="1.8"/><circle cx="19.2" cy="12" r="1.8"/><circle cx="12" cy="19.2" r="1.8"/><circle cx="4.8" cy="12" r="1.8"/>',
};

export function glyphHtml(name: string): string {
  const strokes = STROKES[name];
  return strokes
    ? `<svg viewBox="0 0 24 24" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" style="display:block" aria-hidden="true">${strokes}</svg>`
    : escapeHtml(name);
}
