import { Direction, Frame, MAP_SIZE, PLAYERS, PlayerFrame } from '../engine/protocol';

export const PLAYER_COLORS = ['#4da3ff', '#ffa14a'] as const;
export const MAX_HEALTH = 3;

const FLOOR = '#1b212a';
const GRID = '#262e39';
const WALL = '#5a6778';
const WALL_EDGE = '#6f7e91';
const DARK = '#12161c';

const ANGLES: Record<Direction, number> = { 0: -Math.PI / 2, 1: 0, 2: Math.PI / 2, 3: Math.PI };

export interface Scene {
  readonly walls: Uint8Array;
  readonly frame: Frame;
  readonly showVision: boolean;
}

/** Draws the whole arena. `size` is the side length of the square in canvas units. */
export function drawArena(context: CanvasRenderingContext2D, size: number, scene: Scene): void {
  const tile = size / MAP_SIZE;
  const { walls, frame, showVision } = scene;

  context.fillStyle = FLOOR;
  context.fillRect(0, 0, size, size);
  drawGrid(context, size, tile);
  drawWalls(context, tile, walls);
  if (showVision) {
    for (const player of PLAYERS) {
      drawVision(context, tile, frame.players[player], PLAYER_COLORS[player]);
    }
  }
  // Shots are below the tanks, so letters and health bars stay readable.
  for (const player of PLAYERS) {
    drawShot(context, tile, frame.players[player], player === 0 ? -1 : 1, PLAYER_COLORS[player]);
  }
  for (const player of PLAYERS) {
    drawTank(context, tile, frame.players[player], player === 0 ? 'A' : 'B', PLAYER_COLORS[player]);
  }
}

function drawGrid(context: CanvasRenderingContext2D, size: number, tile: number): void {
  context.strokeStyle = GRID;
  context.lineWidth = 1;
  context.beginPath();
  for (let line = 1; line < MAP_SIZE; line++) {
    const offset = Math.round(line * tile) + 0.5;
    context.moveTo(offset, 0);
    context.lineTo(offset, size);
    context.moveTo(0, offset);
    context.lineTo(size, offset);
  }
  context.stroke();
}

function drawWalls(context: CanvasRenderingContext2D, tile: number, walls: Uint8Array): void {
  forEachTile(walls, (x, y) => {
    // Rounding to whole units avoids thin gaps between neighbouring walls.
    const [left, top] = [Math.round(x * tile), Math.round(y * tile)];
    const [right, bottom] = [Math.round((x + 1) * tile), Math.round((y + 1) * tile)];
    context.fillStyle = WALL;
    context.fillRect(left, top, right - left, bottom - top);
    const hasWallAbove = y > 0 && walls[(y - 1) * MAP_SIZE + x] === 1;
    if (hasWallAbove) return;
    context.fillStyle = WALL_EDGE;
    context.fillRect(left, top, right - left, Math.max(1, Math.round(tile * 0.12)));
  });
}

function drawVision(
  context: CanvasRenderingContext2D,
  tile: number,
  player: PlayerFrame,
  color: string,
): void {
  context.globalAlpha = 0.2;
  context.fillStyle = color;
  forEachTile(player.visible, (x, y) => context.fillRect(x * tile, y * tile, tile, tile));
  context.globalAlpha = 1;
}

function drawTank(
  context: CanvasRenderingContext2D,
  tile: number,
  tank: PlayerFrame,
  letter: string,
  color: string,
): void {
  const destroyed = tank.health === 0;
  context.save();
  context.translate((tank.x + 0.5) * tile, (tank.y + 0.5) * tile);

  context.save();
  context.rotate(ANGLES[tank.direction]);
  context.globalAlpha = destroyed ? 0.45 : 1;
  // Tracks, barrel and body, drawn facing east.
  context.fillStyle = DARK;
  context.fillRect(-tile * 0.5, -tile * 0.5, tile * 0.95, tile);
  context.fillStyle = '#ffffff';
  context.fillRect(0, -tile * 0.13, tile * 0.85, tile * 0.26);
  context.fillStyle = color;
  context.fillRect(-tile * 0.42, -tile * 0.38, tile * 0.8, tile * 0.76);
  context.restore();

  context.fillStyle = DARK;
  context.font = `700 ${tile * 0.62}px system-ui, sans-serif`;
  context.textAlign = 'center';
  context.textBaseline = 'middle';
  context.fillText(destroyed ? '×' : letter, 0, tile * 0.04);

  drawHealth(context, tile, tank);
  context.restore();
}

/** Draws one bar per health point, above the tank or below it at the top of the map. */
function drawHealth(context: CanvasRenderingContext2D, tile: number, tank: PlayerFrame): void {
  const width = tile * 0.42;
  const gap = tile * 0.1;
  const height = tile * 0.2;
  const total = MAX_HEALTH * width + (MAX_HEALTH - 1) * gap;
  // Keep all bars inside the map when the tank is at its side.
  const center = (tank.x + 0.5) * tile;
  const shift = Math.max(0, total / 2 - center) - Math.max(0, center + total / 2 - MAP_SIZE * tile);
  const top = tank.y === 0 ? tile * 0.7 : -tile * 0.9;
  for (let point = 0; point < MAX_HEALTH; point++) {
    const left = shift - total / 2 + point * (width + gap);
    context.fillStyle = DARK;
    context.fillRect(left - 1, top - 1, width + 2, height + 2);
    context.fillStyle = point < tank.health ? '#7ee0a2' : '#4a3338';
    context.fillRect(left, top, width, height);
  }
}

/** `side` is -1 or 1 and moves the line sideways, so two opposite shots stay apart. */
function drawShot(
  context: CanvasRenderingContext2D,
  tile: number,
  tank: PlayerFrame,
  side: number,
  color: string,
): void {
  if (!tank.shot) return;
  const { x, y, hit } = tank.shot;
  const offset = side * tile * 0.16;
  const [sideX, sideY] = x === tank.x ? [offset, 0] : [0, offset];

  context.strokeStyle = color;
  context.lineWidth = Math.max(2, tile * 0.16);
  context.setLineDash([tile * 0.5, tile * 0.3]);
  context.beginPath();
  context.moveTo((tank.x + 0.5) * tile + sideX, (tank.y + 0.5) * tile + sideY);
  context.lineTo((x + 0.5) * tile + sideX, (y + 0.5) * tile + sideY);
  context.stroke();
  context.setLineDash([]);

  if (hit) {
    context.strokeStyle = '#ff5d5d';
    context.lineWidth = Math.max(2, tile * 0.16);
    context.beginPath();
    context.arc((x + 0.5) * tile, (y + 0.5) * tile, tile * 0.85, 0, 2 * Math.PI);
    context.stroke();
  }
}

function forEachTile(tiles: Uint8Array, visit: (x: number, y: number) => void): void {
  tiles.forEach((value, index) => {
    if (value) visit(index % MAP_SIZE, Math.floor(index / MAP_SIZE));
  });
}
