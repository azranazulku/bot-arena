import { Component, computed, inject, input } from '@angular/core';
import { MatchRunner } from '../engine/match-runner';
import { PLAYERS } from '../engine/protocol';
import { summarize } from './report';

/** Result and statistics of a finished match. */
@Component({
  selector: 'app-match-summary',
  template: `
    <section class="panel" aria-label="Result">
      <h2 role="status">
        @if (winner(); as name) {
          <bdi class="name">{{ name }}</bdi> ({{ runner.outcome() === 1 ? 'A' : 'B' }}) wins
        } @else {
          Draw
        }
        after {{ turns() }} turns
      </h2>
      <table>
        <thead>
          <tr>
            <td></td>
            <th scope="col"><span class="badge player-A"></span>A</th>
            <th scope="col"><span class="badge player-B"></span>B</th>
          </tr>
        </thead>
        <tbody>
          @for (row of rows(); track row.label) {
            <tr>
              <th scope="row">{{ row.label }}</th>
              @for (value of row.values; track $index) {
                <td>{{ value }}</td>
              }
            </tr>
          }
        </tbody>
      </table>
    </section>
  `,
})
export class MatchSummary {
  protected readonly runner = inject(MatchRunner);

  readonly names = input.required<readonly [string, string]>();

  protected readonly winner = computed(() => {
    const outcome = this.runner.outcome();
    return outcome ? this.names()[outcome - 1] : null;
  });
  protected readonly turns = computed(() => this.runner.frames().length - 1);
  protected readonly rows = computed(() => {
    const bots = PLAYERS.map((player) => summarize(this.runner.frames(), player));
    return [
      { label: 'Health', values: bots.map((bot) => bot.health) },
      { label: 'Shots hit', values: bots.map((bot) => `${bot.hits} of ${bot.shots}`) },
      { label: 'Tiles moved', values: bots.map((bot) => bot.tilesMoved) },
      { label: 'Scans', values: bots.map((bot) => bot.scans) },
      { label: 'Crashed', values: bots.map((bot) => (bot.crash ? 'yes' : 'no')) },
    ];
  });
}
