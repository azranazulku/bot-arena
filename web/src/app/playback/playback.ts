import { Injectable, computed, effect, inject, linkedSignal, signal } from '@angular/core';
import { MatchRunner } from '../engine/match-runner';

/** Speeds to choose from, in turns per second. */
export const SPEEDS = [2, 5, 10, 20, 50] as const;

/** Decides which turn of the current match is shown. */
@Injectable({ providedIn: 'root' })
export class Playback {
  private readonly runner = inject(MatchRunner);

  /** Number of the last turn received. */
  readonly lastTurn = computed(() => Math.max(0, this.runner.frames().length - 1));
  /** The turn shown. Goes back to the start when a new match begins. */
  private readonly position = linkedSignal<Uint8Array | null, number>({
    source: this.runner.walls,
    computation: () => 0,
  });
  readonly turn = computed(() => Math.min(this.position(), this.lastTurn()));
  readonly frame = computed(() => this.runner.frames()[this.turn()] ?? null);
  readonly isAtEnd = computed(
    () => this.turn() === this.lastTurn() && this.runner.status() !== 'running',
  );

  readonly speed = signal<number>(10);
  readonly isPlaying = signal(false);

  constructor() {
    effect((onCleanup) => {
      if (!this.isPlaying()) return;
      const timer = setInterval(() => this.advance(), 1000 / this.speed());
      onCleanup(() => clearInterval(timer));
    });
  }

  toggle(): void {
    if (!this.isPlaying() && this.isAtEnd()) this.position.set(0);
    this.isPlaying.update((isPlaying) => !isPlaying);
  }

  /** Pauses and moves by `turns`, which may be negative. */
  step(turns: number): void {
    this.seek(this.turn() + turns);
  }

  /** Pauses and shows the given turn. */
  seek(turn: number): void {
    this.isPlaying.set(false);
    this.position.set(Math.max(0, Math.min(turn, this.lastTurn())));
  }

  private advance(): void {
    if (this.turn() < this.lastTurn()) this.position.set(this.turn() + 1);
    else if (this.isAtEnd()) this.isPlaying.set(false);
    // Otherwise the next turn is still being computed.
  }
}
