import { Component, inject } from '@angular/core';
import { Playback, SPEEDS } from './playback';

@Component({
  selector: 'app-playback-controls',
  template: `
    <div class="controls" role="group" aria-label="Playback">
      <button type="button" (click)="playback.seek(0)" [disabled]="playback.turn() === 0">
        First
      </button>
      <button type="button" (click)="playback.step(-1)" [disabled]="playback.turn() === 0">
        Back
      </button>
      <button
        type="button"
        class="primary play"
        (click)="playback.toggle()"
        [disabled]="playback.lastTurn() === 0"
      >
        {{ playback.isPlaying() ? 'Pause' : 'Play' }}
      </button>
      <button
        type="button"
        (click)="playback.step(1)"
        [disabled]="playback.turn() === playback.lastTurn()"
      >
        Next
      </button>
      <button
        type="button"
        (click)="playback.seek(playback.lastTurn())"
        [disabled]="playback.turn() === playback.lastTurn()"
      >
        Last
      </button>
      <label class="inline">
        Speed
        <select (change)="setSpeed($event)">
          @for (speed of speeds; track speed) {
            <option [value]="speed" [selected]="speed === playback.speed()">
              {{ speed }} turns/s
            </option>
          }
        </select>
      </label>
    </div>
    <div class="timeline">
      <input
        type="range"
        aria-label="Turn"
        min="0"
        [max]="playback.lastTurn()"
        [value]="playback.turn()"
        (input)="seek($event)"
      />
      <output>Turn {{ playback.turn() }} of {{ playback.lastTurn() }}</output>
    </div>
  `,
})
export class PlaybackControls {
  protected readonly playback = inject(Playback);
  protected readonly speeds = SPEEDS;

  protected setSpeed(event: Event): void {
    this.playback.speed.set(Number((event.target as HTMLSelectElement).value));
  }

  protected seek(event: Event): void {
    this.playback.seek(Number((event.target as HTMLInputElement).value));
  }
}
