export interface RadialSectorItem {
  id: string;
  action: boolean;
}

export interface RadialSectorOptions {
  centerX: number;
  centerY: number;
  deadzonePx: number;
  items: number;
}

const FOUR_WAY_DIRECTIONS = ["right", "down", "left", "up"];
const EIGHT_WAY_DIRECTIONS = [
  "right",
  "down_right",
  "down",
  "down_left",
  "left",
  "up_left",
  "up",
  "up_right",
];

function directionFromVector(dx: number, dy: number, items: number): string {
  const directions = items === 4 ? FOUR_WAY_DIRECTIONS : EIGHT_WAY_DIRECTIONS;
  const sectorSize = 360 / directions.length;
  const angle = (Math.atan2(dy, dx) * 180 / Math.PI + 360) % 360;
  const index = Math.floor(((angle + sectorSize / 2) % 360) / sectorSize);
  return directions[index];
}

export function findHoveredRadialSector(
  mouseX: number,
  mouseY: number,
  actionItems: RadialSectorItem[],
  options: RadialSectorOptions,
): string | null {
  const dx = mouseX - options.centerX;
  const dy = mouseY - options.centerY;
  const distance = Math.sqrt(dx * dx + dy * dy);
  if (distance < options.deadzonePx) {
    return null;
  }

  const direction = directionFromVector(dx, dy, options.items);
  return actionItems.some((item) => item.action && item.id === direction)
    ? direction
    : null;
}
