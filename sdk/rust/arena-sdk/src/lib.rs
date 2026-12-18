//! Bot Arena SDK for Rust.
//!
//! A bot is a program with a `main` function that calls [`yield_action`] once per turn:
//!
//! ```ignore
//! #![no_std]
//! #![no_main]
//!
//! use arena_sdk::{Action, get_state, yield_action};
//!
//! arena_sdk::entry!(main);
//!
//! fn main() {
//!     loop {
//!         let state = get_state();
//!         yield_action(if state.enemy_visible != 0 { Action::Fire } else { Action::TurnLeft });
//!     }
//! }
//! ```
//!
//! Every turn has an instruction budget: 1,000,000 for the first turn and 100,000 for each
//! later one. A bot that runs out waits in that turn and continues where it stopped in the
//! next one. A bot that panics logs where, and is stopped for the rest of the match.
//!
//! `docs/DESIGN.md` describes the rules of the game.

#![no_std]
#![warn(missing_docs)]

mod call;
mod log;
#[cfg(target_arch = "riscv32")]
mod runtime;
mod state;

pub use call::{Action, fuel_left, get_state, random, yield_action};
#[doc(hidden)]
pub use log::log_line;
pub use log::{MAX_LOG, log};
pub use state::{
    EAST, MAP_SIZE, NORTH, SOUTH, STATE_VERSION, TILE_FREE, TILE_UNKNOWN, TILE_WALL, TurnState,
    WEST,
};

/// Makes a function the start of the bot. If it returns, the tank waits for the rest of the
/// match.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        // SAFETY: The SDK's startup code calls this symbol, and expects exactly this
        // signature. Defining it twice is a linker error.
        #[unsafe(no_mangle)]
        extern "C" fn arena_main() {
            $main();
        }
    };
}
