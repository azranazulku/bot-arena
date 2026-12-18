import { Component, effect, inject, signal } from '@angular/core';
import { Bot } from '../bots/bot';
import { readBotFile } from '../bots/bot-file';
import { MatchRunner } from '../engine/match-runner';
import { Api, LadderBot, messageOf } from './api';

/** Uploads bots to the server and lists those of the user. */
@Component({
  selector: 'app-my-bots',
  template: `
    <header class="page-header">
      <h1>My bots</h1>
      <p>
        Uploaded bots join the ladder right away. You can have 3 active bots. Everybody can see
        their names, matches and logs, but not their programs.
      </p>
    </header>
    @if (api.user() === null) {
      <p class="notice">
        <a class="button" href="/api/auth/login">Log in with GitHub</a>
        to upload bots. Only your public profile is used.
      </p>
    } @else if (api.user()) {
      <form class="panel notice narrow" aria-label="Upload a bot" (submit)="upload($event)">
        <div class="row">
          <label class="field">
            Name
            <input
              type="text"
              autocomplete="off"
              required
              maxlength="40"
              [value]="name()"
              (input)="setName($event)"
            />
          </label>
          <label class="button upload">
            Choose ELF
            <input type="file" aria-label="ELF file" (change)="choose($event)" />
          </label>
        </div>
        @if (program(); as program) {
          <p class="muted">
            File: <bdi>{{ program.name }}</bdi>
          </p>
        }
        @if (error()) {
          <p class="error" role="alert">{{ error() }}</p>
        }
        <button type="submit" class="primary" [disabled]="!program() || isBusy()">
          Upload to the ladder
        </button>
      </form>
      @if (bots(); as bots) {
        <div class="scroll">
          <table class="list">
            <thead>
              <tr>
                <th scope="col">Bot</th>
                <th scope="col" class="number">Rating</th>
                <th scope="col" class="number">Games</th>
                <th scope="col">Status</th>
              </tr>
            </thead>
            <tbody>
              @for (bot of bots; track bot.id) {
                <tr>
                  <td>
                    <a [href]="'#/bots/' + bot.id + '/matches'"
                      ><bdi>{{ bot.name }}</bdi></a
                    >
                  </td>
                  <td class="number">{{ bot.rating }}</td>
                  <td class="number">{{ bot.games }}</td>
                  <td>
                    @if (bot.active) {
                      <button
                        type="button"
                        [attr.aria-label]="'Retire ' + bot.name"
                        [disabled]="isBusy()"
                        (click)="retire(bot)"
                      >
                        Retire
                      </button>
                    } @else {
                      <span class="muted">retired</span>
                    }
                  </td>
                </tr>
              } @empty {
                <tr>
                  <td colspan="4" class="muted">No bots yet</td>
                </tr>
              }
            </tbody>
          </table>
        </div>
      }
    }
  `,
})
export class MyBots {
  private readonly runner = inject(MatchRunner);
  protected readonly api = inject(Api);

  protected readonly bots = signal<readonly LadderBot[] | null>(null);
  protected readonly name = signal('');
  protected readonly program = signal<Bot | null>(null);
  protected readonly isBusy = signal(false);
  protected readonly error = signal('');

  constructor() {
    effect(() => {
      if (this.api.user()) void this.act('Your bots could not be loaded', async () => {});
    });
  }

  protected setName(event: Event): void {
    this.name.set((event.target as HTMLInputElement).value);
  }

  protected async choose(event: Event): Promise<void> {
    const element = event.target as HTMLInputElement;
    const file = element.files?.[0];
    if (!file) return;
    this.error.set('');
    this.program.set(null);
    try {
      const program = await readBotFile(file, (program) => this.runner.check(program));
      this.program.set(program);
      if (!this.name()) this.name.set(program.name.slice(0, 40));
    } catch (error) {
      this.error.set(`This file cannot be used: ${messageOf(error)}.`);
    } finally {
      // Allows choosing the same file again after it was rebuilt.
      element.value = '';
    }
  }

  protected upload(event: Event): void {
    event.preventDefault();
    const program = this.program();
    if (!program) return;
    void this.act('The bot could not be uploaded', async () => {
      await this.api.upload(this.name(), await program.load());
      this.program.set(null);
      this.name.set('');
    });
  }

  protected retire(bot: LadderBot): void {
    if (!confirm(`Retire ${bot.name}? It leaves the ladder and cannot return.`)) return;
    void this.act('The bot could not be retired', () => this.api.retire(bot.id));
  }

  /** Does something and then loads the list of bots again. */
  private async act(problem: string, action: () => Promise<void>): Promise<void> {
    this.isBusy.set(true);
    this.error.set('');
    try {
      await action();
      this.bots.set(await this.api.myBots());
    } catch (error) {
      this.error.set(`${problem}: ${messageOf(error)}.`);
    } finally {
      this.isBusy.set(false);
    }
  }
}
