import { Component } from '@angular/core';

const EXAMPLE = `#include "arena.h"

int main(void) {
    static TurnState s;
    for (;;) {
        arena_get_state(&s, sizeof s);

        if (s.enemy_visible) {
            arena_yield(ACT_FIRE);
        } else if (arena_random() % 4 == 0) {
            arena_yield(ACT_TURN_RIGHT);
        } else {
            arena_yield(ACT_FORWARD);
        }
    }
}`;

const BUILD = `git clone https://github.com/azranazulku/bot-arena.git
cd bot-arena
cp -r sdk/c/template my-bot
make -C my-bot SDK="$PWD/sdk/c"`;

/** Explains how bots work and how to build one. */
@Component({
  selector: 'app-how-it-works',
  templateUrl: './how-it-works.html',
})
export class HowItWorks {
  protected readonly example = EXAMPLE;
  protected readonly build = BUILD;
  protected readonly calls = [
    { number: 1, name: 'yield(action)', effect: 'Ends the turn with an action' },
    {
      number: 2,
      name: 'get_state(ptr, len)',
      effect: 'Writes what the tank knows into the bot’s memory; returns the bytes written',
    },
    { number: 3, name: 'random()', effect: 'Returns a 32-bit number derived from the seed' },
    {
      number: 4,
      name: 'log(ptr, len)',
      effect: 'Logs up to 256 bytes of text per turn; returns the bytes accepted',
    },
    { number: 5, name: 'fuel_left()', effect: 'Returns the instructions left in this turn' },
  ];
}
