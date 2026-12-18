import { Component, computed, inject, signal } from '@angular/core';
import { Arena } from './arena/arena';
import { BUILT_IN_BOTS, loadBuiltIn } from './bots/built-in';
import { MatchRunner } from './engine/match-runner';
import { Playback } from './playback/playback';
import { PlaybackControls } from './playback/playback-controls';
import { parseSeed, randomSeed } from './playback/seed';

@Component({
  selector: 'app-root',
  imports: [Arena, PlaybackControls],
  templateUrl: './app.html',
})
export class App {
  protected readonly runner = inject(MatchRunner);
  protected readonly playback = inject(Playback);

  protected readonly seedText = signal('2');
  protected readonly seed = computed(() => parseSeed(this.seedText()));
  protected readonly showVision = signal(true);

  protected setSeed(event: Event): void {
    this.seedText.set((event.target as HTMLInputElement).value);
  }

  protected useRandomSeed(): void {
    this.seedText.set(randomSeed().toString());
  }

  protected setVision(event: Event): void {
    this.showVision.set((event.target as HTMLInputElement).checked);
  }

  protected async run(event: Event): Promise<void> {
    event.preventDefault();
    const seed = this.seed();
    if (seed === null) return;
    const [first, second] = await Promise.all([
      loadBuiltIn(BUILT_IN_BOTS[0]),
      loadBuiltIn(BUILT_IN_BOTS[1]),
    ]);
    this.runner.start([first, second], seed);
    this.playback.isPlaying.set(true);
  }
}
