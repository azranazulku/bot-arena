import { Component, DestroyRef, inject, signal } from '@angular/core';
import { Playground } from '../playground';
import { Api, messageOf } from './api';
import { Ladder } from './ladder';
import { MatchView } from './match-view';
import { Matches } from './matches';
import { MyBots } from './my-bots';
import { parsePage } from './page';

/** The app as the server delivers it: the playground and everything that needs the server. */
@Component({
  selector: 'app-root',
  imports: [Ladder, MatchView, Matches, MyBots, Playground],
  template: `
    <nav class="navigation" aria-label="Main">
      @for (link of links; track link.kind) {
        <a [href]="link.address" [attr.aria-current]="page().kind === link.kind ? 'page' : null">{{
          link.text
        }}</a>
      }
      <span class="account">
        @if (api.user(); as user) {
          <bdi class="name">{{ user.login }}</bdi>
          <button type="button" (click)="logOut()">Log out</button>
        } @else if (api.user() === null) {
          <a class="button" href="/api/auth/login">Log in with GitHub</a>
        }
      </span>
    </nav>
    @if (error()) {
      <p class="error notice" role="alert">{{ error() }}</p>
    }
    @switch (page().kind) {
      @case ('ladder') {
        <app-ladder />
      }
      @case ('bots') {
        <app-my-bots />
      }
      @case ('matches') {
        <app-matches [bot]="bot()" />
      }
      @case ('match') {
        <app-match-view [id]="matchId()" />
      }
      @default {
        <app-playground />
      }
    }
  `,
})
export class App {
  protected readonly api = inject(Api);
  protected readonly page = signal(parsePage(location.hash));
  protected readonly error = signal('');
  protected readonly links = [
    { kind: 'playground', address: '#/', text: 'Playground' },
    { kind: 'ladder', address: '#/ladder', text: 'Ladder' },
    { kind: 'matches', address: '#/matches', text: 'Matches' },
    { kind: 'bots', address: '#/bots', text: 'My bots' },
  ] as const;

  constructor() {
    const update = () => {
      this.error.set('');
      this.page.set(parsePage(location.hash));
    };
    addEventListener('hashchange', update);
    inject(DestroyRef).onDestroy(() => removeEventListener('hashchange', update));

    if (new URLSearchParams(location.search).get('login') === 'failed') {
      this.error.set('The login did not work. Please try again.');
      // Reloading the page should not show the message again.
      history.replaceState(null, '', location.pathname + location.hash);
    }
  }

  protected bot(): number | null {
    const page = this.page();
    return page.kind === 'matches' ? page.bot : null;
  }

  protected matchId(): number {
    const page = this.page();
    return page.kind === 'match' ? page.id : 0;
  }

  protected async logOut(): Promise<void> {
    try {
      await this.api.logOut();
    } catch (error) {
      this.error.set(`You could not be logged out: ${messageOf(error)}.`);
    }
  }
}
