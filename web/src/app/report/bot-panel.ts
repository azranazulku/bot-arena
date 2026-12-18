import {
  Component,
  ElementRef,
  afterRenderEffect,
  computed,
  inject,
  input,
  viewChild,
} from '@angular/core';
import { MatchRunner } from '../engine/match-runner';
import { ACTIONS, Player } from '../engine/protocol';
import { Playback } from '../playback/playback';
import { collectLog, isSameLog } from './report';

const MAX_LOG_LINES = 100;

/** Debug information about one bot at the turn shown. */
@Component({
  selector: 'app-bot-panel',
  template: `
    <section class="panel debug" [attr.aria-label]="'Bot ' + letter()">
      <h2>
        <span class="badge" [class]="'player-' + letter()"></span>{{ letter() }}:
        <bdi class="name" [title]="name()">{{ name() }}</bdi>
      </h2>
      <dl class="facts">
        <div>
          <dt>Action</dt>
          <dd>{{ action() }}</dd>
        </div>
        <div>
          <dt>Health</dt>
          <dd>{{ state()?.health ?? '–' }}</dd>
        </div>
        <div>
          <dt>Fuel left</dt>
          <dd>{{ fuel() }}</dd>
        </div>
      </dl>
      @if (state()?.crash; as crash) {
        <p class="error">Crashed: {{ crash }}</p>
      }
      <!-- The text comes from the bot. Interpolation always shows it as plain text. -->
      <div #log class="log" role="group" tabindex="0" [attr.aria-label]="'Log of bot ' + letter()">
        @for (entry of entries(); track $index) {
          <div class="entry">
            <span class="turn">{{ entry.turn }}</span>
            <bdi>{{ entry.text }}</bdi>
          </div>
        } @empty {
          <span class="muted">No log output so far</span>
        }
      </div>
    </section>
  `,
})
export class BotPanel {
  private readonly runner = inject(MatchRunner);
  private readonly playback = inject(Playback);
  private readonly log = viewChild.required<ElementRef<HTMLElement>>('log');

  readonly player = input.required<Player>();
  readonly name = input.required<string>();

  protected readonly letter = computed(() => 'AB'[this.player()]);
  protected readonly state = computed(() => this.playback.frame()?.players[this.player()]);
  protected readonly action = computed(() => {
    const action = this.state()?.action;
    return action == null ? '–' : ACTIONS[action];
  });
  protected readonly fuel = computed(() => this.state()?.fuelLeft?.toLocaleString('en') ?? '–');
  /** The log up to the turn shown. Only changes when there are other lines to show. */
  protected readonly entries = computed(
    () => collectLog(this.runner.frames(), this.player(), this.playback.turn(), MAX_LOG_LINES),
    { equal: isSameLog },
  );

  constructor() {
    // Keep the newest line in view, without disturbing a user who scrolls between lines.
    afterRenderEffect(() => {
      this.entries();
      const element = this.log().nativeElement;
      element.scrollTop = element.scrollHeight;
    });
  }
}
