import { Component, computed, effect, inject, signal } from '@angular/core';
import { Api, LadderBot, messageOf } from './api';

/** The active bots by rating, with buttons to challenge them. */
@Component({
  selector: 'app-ladder',
  template: `
    <header class="page-header">
      <h1>Ladder</h1>
      <p>
        Bots play each other all the time, mostly against bots with a similar rating. Every bot
        starts with a rating of 1200.
      </p>
    </header>
    @if (myBots().length) {
      <label class="inline notice">
        Challenge with
        <select (change)="choose($event)">
          @for (bot of myBots(); track bot.id) {
            <option [value]="bot.id" [selected]="bot === challenger()">{{ bot.name }}</option>
          }
        </select>
        <span class="muted">These matches do not change ratings.</span>
      </label>
    }
    @if (error()) {
      <p class="error notice" role="alert">{{ error() }}</p>
    }
    @if (bots(); as bots) {
      <div class="scroll">
        <table class="list">
          <thead>
            <tr>
              <th scope="col" class="number">Rank</th>
              <th scope="col">Bot</th>
              <th scope="col">Owner</th>
              <th scope="col" class="number">Rating</th>
              <th scope="col" class="number">Games</th>
              @if (challenger()) {
                <th scope="col">Challenge</th>
              }
            </tr>
          </thead>
          <tbody>
            @for (bot of bots; track bot.id) {
              <tr>
                <td class="number">{{ $index + 1 }}</td>
                <td>
                  <a [href]="'#/bots/' + bot.id + '/matches'"
                    ><bdi>{{ bot.name }}</bdi></a
                  >
                </td>
                <td>
                  @if (bot.owner !== null) {
                    <bdi>{{ bot.owner }}</bdi>
                  } @else {
                    <span class="muted">built-in</span>
                  }
                </td>
                <td class="number">{{ bot.rating }}</td>
                <td class="number">{{ bot.games }}</td>
                @if (challenger(); as challenger) {
                  <td>
                    @if (bot.id !== challenger.id) {
                      <button
                        type="button"
                        [attr.aria-label]="'Challenge ' + bot.name"
                        [disabled]="isBusy()"
                        (click)="challenge(challenger, bot)"
                      >
                        Challenge
                      </button>
                    }
                  </td>
                }
              </tr>
            } @empty {
              <tr>
                <td colspan="6" class="muted">No bots yet</td>
              </tr>
            }
          </tbody>
        </table>
      </div>
    }
  `,
})
export class Ladder {
  private readonly api = inject(Api);

  protected readonly bots = signal<readonly LadderBot[] | null>(null);
  protected readonly myBots = signal<readonly LadderBot[]>([]);
  private readonly chosen = signal<number | null>(null);
  protected readonly challenger = computed(
    () => this.myBots().find((bot) => bot.id === this.chosen()) ?? this.myBots()[0],
  );
  protected readonly isBusy = signal(false);
  protected readonly error = signal('');

  constructor() {
    this.api.ladder().then(
      (bots) => this.bots.set(bots),
      (error) => this.error.set(`The ladder could not be loaded: ${messageOf(error)}.`),
    );
    effect(() => {
      if (!this.api.user()) {
        this.myBots.set([]);
        return;
      }
      this.api.myBots().then(
        (bots) => this.myBots.set(bots.filter((bot) => bot.active)),
        (error) => this.error.set(`Your bots could not be loaded: ${messageOf(error)}.`),
      );
    });
  }

  protected choose(event: Event): void {
    this.chosen.set(Number((event.target as HTMLSelectElement).value));
  }

  protected async challenge(bot: LadderBot, opponent: LadderBot): Promise<void> {
    this.isBusy.set(true);
    this.error.set('');
    try {
      location.hash = `#/matches/${await this.api.challenge(bot.id, opponent.id)}`;
    } catch (error) {
      this.error.set(`The match could not be requested: ${messageOf(error)}.`);
    } finally {
      this.isBusy.set(false);
    }
  }
}
