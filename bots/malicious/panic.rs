//! Panics in its first turn, after logging a message.

#![no_std]
#![no_main]

use arena_sdk::{TurnState, get_state};

arena_sdk::entry!(main);

fn main() {
    let state: TurnState = get_state();
    arena_sdk::log!("about to panic");
    // The turn is not known when compiling, so this is a real bounds check.
    let row = state.map[usize::from(state.turn) + 100];
    arena_sdk::log!("never reached: {}", row[0]);
}
