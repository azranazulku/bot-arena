import type * as ArenaWasm from '../../../generated/engine/arena_wasm';
import {
  Direction,
  Frame,
  Outcome,
  Player,
  PlayerFrame,
  WorkerMessage,
  WorkerRequest,
} from './protocol';

/** The part of the WebAssembly module that is needed here. */
export type Engine = Pick<typeof ArenaWasm, 'BrowserMatch' | 'BrowserReplay' | 'checkBot'>;

/** Turns per message. Sending them in groups keeps the page responsive. */
const BATCH_SIZE = 20;

/** Answers a request with one or more messages. Runs inside the worker. */
export function handleRequest(
  engine: Engine,
  request: WorkerRequest,
  post: (message: WorkerMessage) => void,
): void {
  try {
    if (request.kind === 'check') {
      engine.checkBot(request.file);
      post({ kind: 'checked' });
    } else if (request.kind === 'play') {
      const match = new engine.BrowserMatch(request.bots[0], request.bots[1], request.seed);
      play(match, () => match.replay() as Uint8Array<ArrayBuffer>, post);
    } else {
      play(new engine.BrowserReplay(request.file), () => request.file, post);
    }
  } catch (error) {
    post({ kind: 'failed', reason: error instanceof Error ? error.message : String(error) });
  }
}

/** Sends every turn of a match or of a recorded match. */
function play(
  match: ArenaWasm.BrowserMatch | ArenaWasm.BrowserReplay,
  getReplay: () => Uint8Array<ArrayBuffer>,
  post: (message: WorkerMessage) => void,
): void {
  post({ kind: 'started', walls: match.walls(), frame: copyFrame(match.current()) });

  let frames: Frame[] = [];
  for (let next = match.step(); next; next = match.step()) {
    frames.push(copyFrame(next));
    if (frames.length === BATCH_SIZE) {
      post({ kind: 'frames', frames });
      frames = [];
    }
  }
  post({ kind: 'frames', frames });
  post({
    kind: 'finished',
    outcome: match.outcome() as Outcome,
    replay: getReplay(),
  });
}

/** Copies a frame out of WebAssembly memory and frees it there. */
function copyFrame(frame: ArenaWasm.Frame): Frame {
  const copy: Frame = {
    turn: frame.turn,
    players: [copyPlayer(frame, 0), copyPlayer(frame, 1)],
  };
  frame.free();
  return copy;
}

function copyPlayer(frame: ArenaWasm.Frame, player: Player): PlayerFrame {
  const [x, y, direction, health] = frame.tank(player)!;
  const shot = frame.shot(player);
  return {
    x,
    y,
    direction: direction as Direction,
    health,
    action: frame.action(player) ?? null,
    log: frame.log(player) ?? '',
    fuelLeft: frame.fuelLeft(player) ?? null,
    shot: shot ? { x: shot[0], y: shot[1], hit: shot[2] === 1 } : null,
    crash: frame.crash(player) ?? null,
    visible: frame.visible(player)!,
  };
}
