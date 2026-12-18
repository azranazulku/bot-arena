import { ACTIONS, Frame, Player } from '../engine/protocol';

export interface LogEntry {
  readonly turn: number;
  readonly text: string;
}

/** Returns the last `limit` log entries of a player up to and including `turn`. */
export function collectLog(
  frames: readonly Frame[],
  player: Player,
  turn: number,
  limit: number,
): LogEntry[] {
  const entries: LogEntry[] = [];
  for (let index = Math.min(turn, frames.length - 1); index >= 0; index--) {
    if (entries.length === limit) break;
    const text = frames[index].players[player].log;
    if (text) entries.push({ turn: frames[index].turn, text });
  }
  return entries.reverse();
}

export interface Summary {
  readonly health: number;
  readonly shots: number;
  readonly hits: number;
  readonly tilesMoved: number;
  readonly scans: number;
  readonly crash: string | null;
}

const SCAN = ACTIONS.indexOf('Scan');

/** Sums up what a player did in a match. `frames` must not be empty. */
export function summarize(frames: readonly Frame[], player: Player): Summary {
  const states = frames.map((frame) => frame.players[player]);
  const last = states[states.length - 1];
  return {
    health: last.health,
    shots: states.filter((state) => state.shot).length,
    hits: states.filter((state) => state.shot?.hit).length,
    tilesMoved: states.filter(
      (state, index) =>
        index > 0 && (state.x !== states[index - 1].x || state.y !== states[index - 1].y),
    ).length,
    scans: states.filter((state) => state.action === SCAN).length,
    crash: last.crash,
  };
}
