#![no_std]
#![no_main]

use arena_sdk::{Action, get_state, random, yield_action};

arena_sdk::entry!(main);

fn main() {
    loop {
        let state = get_state();

        if state.enemy_visible != 0 {
            yield_action(Action::Fire);
        } else if random().is_multiple_of(4) {
            yield_action(Action::TurnRight);
        } else {
            yield_action(Action::Forward);
        }
    }
}
