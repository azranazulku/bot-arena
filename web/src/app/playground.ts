import { Component, computed, inject, signal } from '@angular/core';
import { Arena } from './arena/arena';
import { Bot } from './bots/bot';
import { BotPicker } from './bots/bot-picker';
import { HUNTER, SPINNER } from './bots/built-in';
import { HowItWorks } from './guide/how-it-works';
import { MatchRunner } from './engine/match-runner';
import { Playback } from './playback/playback';
import { PlaybackControls } from './playback/playback-controls';
import { parseSeed, randomSeed } from './playback/seed';
import { BotPanel } from './report/bot-panel';
import { download } from './report/download';
import { MatchSummary } from './report/match-summary';

/** Lets two bots fight in the browser, without any server. */
@Component({
  selector: 'app-playground',
  imports: [Arena, BotPanel, BotPicker, HowItWorks, MatchSummary, PlaybackControls],
  templateUrl: './playground.html',
})
export class Playground {
  private latestRun = 0;

  protected readonly runner = inject(MatchRunner);
  protected readonly playback = inject(Playback);

  // What the next match will use.
  protected readonly firstBot = signal<Bot>(HUNTER);
  protected readonly secondBot = signal<Bot>(SPINNER);
  protected readonly seedText = signal('2');
  protected readonly seed = computed(() => parseSeed(this.seedText()));

  /** The match on screen, which stays the same while the next one is set up. */
  protected readonly match = signal<{ names: [string, string]; seed: bigint } | null>(null);
  protected readonly loadError = signal('');
  protected readonly error = computed(() => this.loadError() || this.runner.error());

  protected readonly showVision = signal(true);
  protected readonly showSummary = computed(
    () => this.runner.status() === 'finished' && this.playback.isAtEnd(),
  );

  constructor() {
    const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;
    void this.run(!reducedMotion);
  }

  protected setSeed(event: Event): void {
    this.seedText.set((event.target as HTMLInputElement).value);
  }

  protected useRandomSeed(): void {
    this.seedText.set(randomSeed().toString());
  }

  protected setVision(event: Event): void {
    this.showVision.set((event.target as HTMLInputElement).checked);
  }

  protected submit(event: Event): void {
    event.preventDefault();
    void this.run(true);
  }

  protected downloadReplay(): void {
    const replay = this.runner.replay();
    if (replay) download(replay, `match-seed-${this.match()?.seed}.replay`);
  }

  private async run(play: boolean): Promise<void> {
    const seed = this.seed();
    if (seed === null) return;
    const run = ++this.latestRun;
    const bots = [this.firstBot(), this.secondBot()] as const;
    this.loadError.set('');
    try {
      const programs = await Promise.all([bots[0].load(), bots[1].load()]);
      // Another match may have been started while the bots were loading.
      if (run !== this.latestRun) return;
      this.match.set({ names: [bots[0].name, bots[1].name], seed });
      this.runner.start(programs, seed);
      this.playback.isPlaying.set(play);
    } catch {
      if (run === this.latestRun) this.loadError.set('the bots could not be loaded');
    }
  }
}
