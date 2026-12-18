import { DestroyRef, Injectable, InjectionToken, inject, signal } from '@angular/core';
import wasmUrl from '../../../generated/engine/arena_wasm_bg.wasm';
import { Frame, Outcome, WorkerMessage, WorkerRequest } from './protocol';

/** Longest time a match may take. The instruction budget normally ends it much sooner. */
export const TIME_LIMIT_MS = 60_000;

/** Creates the match worker. Tests replace it. */
export const CREATE_WORKER = new InjectionToken<() => Worker>('CREATE_WORKER', {
  factory: () => () => new Worker(new URL('./match.worker', import.meta.url), { type: 'module' }),
});

export type Status = 'idle' | 'running' | 'finished' | 'failed';

/** Runs matches in a worker and collects their turns while they arrive. */
@Injectable({ providedIn: 'root' })
export class MatchRunner {
  private readonly createWorker = inject(CREATE_WORKER);
  private stopCurrent = () => {};

  private readonly _status = signal<Status>('idle');
  private readonly _error = signal('');
  private readonly _walls = signal<Uint8Array | null>(null);
  private readonly _frames = signal<readonly Frame[]>([]);
  private readonly _outcome = signal<Outcome | null>(null);
  private readonly _replay = signal<Uint8Array<ArrayBuffer> | null>(null);

  readonly status = this._status.asReadonly();
  /** Why the match could not be played; empty unless the status is `failed`. */
  readonly error = this._error.asReadonly();
  readonly walls = this._walls.asReadonly();
  /** The starting position followed by the turns received so far. */
  readonly frames = this._frames.asReadonly();
  readonly outcome = this._outcome.asReadonly();
  readonly replay = this._replay.asReadonly();

  constructor() {
    inject(DestroyRef).onDestroy(() => this.stopCurrent());
  }

  /** Starts a match and drops the previous one, even if it is still running. */
  start(bots: [Uint8Array, Uint8Array], seed: bigint): void {
    this.show({ kind: 'play', wasmUrl: engineUrl(), bots, seed });
  }

  /** Shows a recorded match, and drops the previous one like `start`. */
  watch(file: Uint8Array<ArrayBuffer>): void {
    this.show({ kind: 'watch', wasmUrl: engineUrl(), file });
  }

  private show(request: WorkerRequest): void {
    this.stopCurrent();
    this._status.set('running');
    this._error.set('');
    this._walls.set(null);
    this._frames.set([]);
    this._outcome.set(null);
    this._replay.set(null);

    this.stopCurrent = this.request(request, (message) => {
      switch (message.kind) {
        case 'started':
          this._walls.set(message.walls);
          this._frames.set([message.frame]);
          return false;
        case 'frames':
          this._frames.update((frames) => [...frames, ...message.frames]);
          return false;
        case 'finished':
          this._outcome.set(message.outcome);
          this._replay.set(message.replay);
          this._status.set('finished');
          return true;
        default:
          this._error.set(message.kind === 'failed' ? message.reason : 'unexpected answer');
          this._status.set('failed');
          return true;
      }
    });
  }

  /** Checks a bot with the engine's ELF loader. Returns what is wrong with it, or null. */
  check(file: Uint8Array): Promise<string | null> {
    return new Promise((resolve) => {
      this.request({ kind: 'check', wasmUrl: engineUrl(), file }, (message) => {
        resolve(message.kind === 'failed' ? message.reason : null);
        return true;
      });
    });
  }

  /**
   * Sends a request to a new worker. The worker is stopped when `onMessage` returns true,
   * when the time limit is reached, or when the returned function is called.
   */
  private request(
    request: WorkerRequest,
    onMessage: (message: WorkerMessage) => boolean,
  ): () => void {
    const worker = this.createWorker();
    const stop = () => {
      clearTimeout(timer);
      worker.onmessage = null;
      worker.onerror = null;
      worker.terminate();
    };
    const receive = (message: WorkerMessage) => {
      if (onMessage(message)) stop();
    };
    const fail = (reason: string) => receive({ kind: 'failed', reason });
    const timer = setTimeout(
      () => fail(`stopped because it took longer than ${TIME_LIMIT_MS / 1000} seconds`),
      TIME_LIMIT_MS,
    );
    worker.onmessage = ({ data }: MessageEvent<WorkerMessage>) => receive(data);
    worker.onerror = () => fail('the match worker stopped unexpectedly');
    worker.postMessage(request);
    return stop;
  }
}

/** The worker has a different base URL, so it needs an absolute address. */
function engineUrl(): string {
  return new URL(wasmUrl, document.baseURI).href;
}
