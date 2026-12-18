#![forbid(unsafe_code)]
// Bots and replay files must never cause a panic, so constructs that can panic are rejected.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]
//! The Tank Arena game: rules, bot calls, matches and replays.
//!
//! A match depends only on its seed and the two bots. Nothing here reads a clock, the
//! environment or any other source of randomness.

mod battle;
mod bot;
mod game;
mod map;
mod replay;
mod rng;
mod turn_state;
mod vision;

pub use battle::{Match, TurnReport, play};
pub use bot::{Bot, BotTurn, CrashReason};
pub use game::{Action, Game, MAX_HEALTH, MAX_TURNS, Outcome, Player, Shot, Tank};
pub use map::{Direction, MAP_SIZE, Map, Pos};
pub use replay::{Crash, MatchResult, Replay, ReplayError, Turn, VerifyError};
pub use turn_state::{TURN_STATE_SIZE, TURN_STATE_VERSION};
