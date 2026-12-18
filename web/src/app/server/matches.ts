import { Component, effect, inject, input, signal } from '@angular/core';
import { Api, MatchInfo, messageOf } from './api';
import { describeResult, formatTime } from './format';

/** Length of a full page, as sent by the server. */
const PAGE_LENGTH = 50;

/** The latest matches, of all bots or of one. */
@Component({
  selector: 'app-matches',
  template: `
    <header class="page-header">
      <h1>{{ bot() === null ? 'Latest matches' : 'Matches of one bot' }}</h1>
      @if (bot() !== null) {
        <p><a href="#/matches">Show the matches of all bots</a></p>
      }
    </header>
    @if (error()) {
      <p class="error notice" role="alert">{{ error() }}</p>
    }
    @if (matches(); as matches) {
      <div class="scroll">
        <table class="list">
          <thead>
            <tr>
              <th scope="col" class="number">Match</th>
              <th scope="col"><span class="badge player-A"></span>Bot A</th>
              <th scope="col"><span class="badge player-B"></span>Bot B</th>
              <th scope="col">Result</th>
              <th scope="col">Kind</th>
              <th scope="col">Time</th>
            </tr>
          </thead>
          <tbody>
            @for (match of matches; track match.id) {
              <tr>
                <td class="number">
                  <a [href]="'#/matches/' + match.id">{{ match.id }}</a>
                </td>
                @for (side of match.sides; track $index) {
                  <td>
                    <a [href]="'#/bots/' + side.bot + '/matches'"
                      ><bdi>{{ side.name }}</bdi></a
                    >
                    @if (side.ratingChange !== null) {
                      &ngsp;<span class="muted">{{ signed(side.ratingChange) }}</span>
                    }
                  </td>
                }
                <td>
                  <bdi>{{ describeResult(match) }}</bdi>
                </td>
                <td>{{ match.rated ? 'Ladder' : 'Challenge' }}</td>
                <td>{{ formatTime(match.createdAt) }}</td>
              </tr>
            } @empty {
              <tr>
                <td colspan="6" class="muted">No matches yet</td>
              </tr>
            }
          </tbody>
        </table>
      </div>
      @if (hasMore()) {
        <button type="button" class="more" [disabled]="isLoading()" (click)="loadMore()">
          Show older matches
        </button>
      }
    }
  `,
})
export class Matches {
  private readonly api = inject(Api);
  private latestRequest = 0;

  /** Only matches of this bot, or null for all. */
  readonly bot = input.required<number | null>();

  protected readonly matches = signal<readonly MatchInfo[] | null>(null);
  protected readonly hasMore = signal(false);
  protected readonly isLoading = signal(false);
  protected readonly error = signal('');
  protected readonly describeResult = describeResult;
  protected readonly formatTime = formatTime;

  constructor() {
    effect(() => {
      const bot = this.bot();
      this.matches.set(null);
      void this.load(bot, []);
    });
  }

  protected signed(change: number): string {
    return change < 0 ? `−${-change}` : `+${change}`;
  }

  protected loadMore(): void {
    void this.load(this.bot(), this.matches() ?? []);
  }

  private async load(bot: number | null, known: readonly MatchInfo[]): Promise<void> {
    const request = ++this.latestRequest;
    this.isLoading.set(true);
    this.error.set('');
    try {
      const older = await this.api.matches(bot, known.at(-1)?.id ?? null);
      if (request !== this.latestRequest) return;
      this.matches.set([...known, ...older]);
      this.hasMore.set(older.length === PAGE_LENGTH);
    } catch (error) {
      if (request !== this.latestRequest) return;
      this.error.set(`The matches could not be loaded: ${messageOf(error)}.`);
    } finally {
      if (request === this.latestRequest) this.isLoading.set(false);
    }
  }
}
