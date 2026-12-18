// Helpers for tests.

import { Frame, PlayerFrame, WorkerMessage, WorkerRequest } from './protocol';

export function playerFrame(changes: Partial<PlayerFrame> = {}): PlayerFrame {
  return {
    x: 3,
    y: 3,
    direction: 1,
    health: 3,
    action: 0,
    log: '',
    fuelLeft: 100_000,
    shot: null,
    crash: null,
    visible: new Uint8Array(32 * 32),
    ...changes,
  };
}

export function frame(
  turn: number,
  first: Partial<PlayerFrame> = {},
  second: Partial<PlayerFrame> = {},
): Frame {
  return { turn, players: [playerFrame(first), playerFrame({ x: 28, y: 28, ...second })] };
}

/** Stands in for the match worker and lets a test send its messages. */
export class FakeWorker {
  onmessage: ((event: MessageEvent<WorkerMessage>) => void) | null = null;
  onerror: (() => void) | null = null;
  readonly requests: WorkerRequest[] = [];
  terminated = false;

  postMessage(request: WorkerRequest): void {
    this.requests.push(request);
  }

  terminate(): void {
    this.terminated = true;
  }

  send(message: WorkerMessage): void {
    this.onmessage?.({ data: message } as MessageEvent<WorkerMessage>);
  }
}
