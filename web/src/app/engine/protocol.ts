// Plain values exchanged between the page and the match worker.

/** Side length of the map in tiles. */
export const MAP_SIZE = 32;

/** Action names, indexed by the action numbers of the bot ABI. */
export const ACTIONS = ['Wait', 'Forward', 'Turn left', 'Turn right', 'Fire', 'Scan'] as const;

export type Player = 0 | 1;
export const PLAYERS: readonly Player[] = [0, 1];

/** 0 north, 1 east, 2 south, 3 west. */
export type Direction = 0 | 1 | 2 | 3;

export interface Shot {
  /** The tile where the shot ended. */
  readonly x: number;
  readonly y: number;
  readonly hit: boolean;
}

/** One player after a turn. */
export interface PlayerFrame {
  readonly x: number;
  readonly y: number;
  readonly direction: Direction;
  readonly health: number;
  /** Index into `ACTIONS`, or null before the first turn. */
  readonly action: number | null;
  /** Text logged in this turn. It comes from the bot: only ever show it as plain text. */
  readonly log: string;
  /** Instructions left at the end of the turn, or null before the first turn and in replays. */
  readonly fuelLeft: number | null;
  readonly shot: Shot | null;
  /** Why and when the bot crashed, or null. */
  readonly crash: string | null;
  /** 1 for every tile in view, row by row. */
  readonly visible: Uint8Array;
}

export interface Frame {
  /** Number of turns played; 0 is the starting position. */
  readonly turn: number;
  readonly players: readonly [PlayerFrame, PlayerFrame];
}

/** 0 for a draw, otherwise 1 or 2 for the winner. */
export type Outcome = 0 | 1 | 2;

export type WorkerRequest =
  | { kind: 'check'; wasmUrl: string; file: Uint8Array }
  | { kind: 'play'; wasmUrl: string; bots: [Uint8Array, Uint8Array]; seed: bigint }
  | { kind: 'watch'; wasmUrl: string; file: Uint8Array<ArrayBuffer> };

export type WorkerMessage =
  | { kind: 'checked' }
  | { kind: 'started'; walls: Uint8Array; frame: Frame }
  | { kind: 'frames'; frames: Frame[] }
  | { kind: 'finished'; outcome: Outcome; replay: Uint8Array<ArrayBuffer> }
  | { kind: 'failed'; reason: string };
