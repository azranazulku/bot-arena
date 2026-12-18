import { Component, computed, effect, inject, input, signal } from '@angular/core';
import { Arena } from '../arena/arena';
import { MatchRunner } from '../engine/match-runner';
import { Playback } from '../playback/playback';
import { PlaybackControls } from '../playback/playback-controls';
import { BotPanel } from '../report/bot-panel';
import { download } from '../report/download';
import { MatchSummary } from '../report/match-summary';
import { Api, MatchInfo, messageOf } from './api';
import { describeResult, formatTime } from './format';

/** Time between two looks at a match that is not finished yet. */
export const POLL_MS = 2000;

/** Shows the replay of a match from the server, as soon as it has been played. */
@Component({
  selector: 'app-match-view',
  imports: [Arena, BotPanel, MatchSummary, PlaybackControls],
  template: `
    <header class="page-header">
      <h1>Match {{ id() }}</h1>
      @if (match(); as match) {
        <p>
          <bdi>{{ match.sides[0].name }}</bdi> against <bdi>{{ match.sides[1].name }}</bdi>,
          {{ match.rated ? 'ladder match' : 'challenge' }}, {{ formatTime(match.createdAt) }}, seed
          {{ match.seed }}
        </p>
      }
    </header>
    @if (error()) {
      <p class="error notice" role="alert">{{ error() }}</p>
    }
    @if (match(); as match) {
      @if (match.status !== 'finished') {
        <p class="notice" role="status">
          {{ describeResult(match) }}{{ match.status === 'failed' ? '' : '…' }}
        </p>
      } @else if (!match.hasReplay) {
        <p class="notice">
          <bdi>{{ describeResult(match) }}</bdi>. The replay has been deleted, because it was older
          than 30 days.
        </p>
      } @else {
        <main class="layout">
          <section class="stage" aria-label="Match">
            <app-arena [walls]="runner.walls()" [frame]="playback.frame()" [showVision]="true" />
            @if (runner.error()) {
              <p class="error" role="alert">The replay cannot be shown: {{ runner.error() }}.</p>
            }
            <app-playback-controls />
            <div class="options">
              <span></span>
              <button type="button" [disabled]="!runner.replay()" (click)="downloadReplay()">
                Download replay
              </button>
            </div>
          </section>
          <div class="side">
            @if (runner.status() === 'finished' && playback.isAtEnd()) {
              <app-match-summary [names]="names()" />
            }
            <app-bot-panel [player]="0" [name]="names()[0]" />
            <app-bot-panel [player]="1" [name]="names()[1]" />
          </div>
        </main>
      }
    }
  `,
})
export class MatchView {
  private readonly api = inject(Api);
  protected readonly runner = inject(MatchRunner);
  protected readonly playback = inject(Playback);

  readonly id = input.required<number>();

  protected readonly match = signal<MatchInfo | null>(null);
  protected readonly error = signal('');
  protected readonly names = computed((): [string, string] => {
    const sides = this.match()?.sides;
    return sides ? [sides[0].name, sides[1].name] : ['', ''];
  });
  protected readonly describeResult = describeResult;
  protected readonly formatTime = formatTime;

  constructor() {
    effect((onCleanup) => {
      const id = this.id();
      let timer: ReturnType<typeof setTimeout> | undefined;
      let isCurrent = true;
      onCleanup(() => {
        isCurrent = false;
        clearTimeout(timer);
      });
      this.match.set(null);
      this.error.set('');

      const load = async () => {
        try {
          const match = await this.api.match(id);
          const replay = match.hasReplay ? await this.api.replay(id) : null;
          if (!isCurrent) return;
          this.error.set('');
          this.match.set(match);
          if (replay) {
            this.runner.watch(replay);
            this.playback.isPlaying.set(!matchMedia('(prefers-reduced-motion: reduce)').matches);
          } else if (match.status === 'queued' || match.status === 'running') {
            timer = setTimeout(load, POLL_MS);
          }
        } catch (error) {
          if (!isCurrent) return;
          this.error.set(`The match could not be loaded: ${messageOf(error)}.`);
        }
      };
      void load();
    });
  }

  protected downloadReplay(): void {
    const replay = this.runner.replay();
    if (replay) download(replay, `match-${this.id()}.replay`);
  }
}
