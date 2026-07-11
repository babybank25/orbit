export interface OverlayEventState {
  isVisible: boolean;
  hoveredItemId: string | null;
}

interface OverlaySelectionPayload {
  selected: string | null;
}

export function applyOverlayShowUpdate(
  _state: OverlayEventState,
  payload: OverlaySelectionPayload,
): OverlayEventState {
  return {
    isVisible: true,
    hoveredItemId: payload.selected,
  };
}

export function applyOverlayConfigReload(
  state: OverlayEventState,
  payload: OverlaySelectionPayload,
): OverlayEventState {
  return {
    ...state,
    hoveredItemId: payload.selected,
  };
}

export function applyOverlayHidden(_state: OverlayEventState): OverlayEventState {
  return {
    isVisible: false,
    hoveredItemId: null,
  };
}
