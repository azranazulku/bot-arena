#![forbid(unsafe_code)]
// A panic would abort the whole module in the browser, so constructs that can panic are
// rejected, as in the crates below this one.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]
//! Makes the game engine available to the browser.
//!
//! This is only a thin layer: it converts between the engine's types and simple values
//! that JavaScript can read. Players are numbered 0 and 1.

use arena_engine::{MAP_SIZE, Match, Outcome, Player, Pos, TurnReport};
use rv_core::Vm;
use wasm_bindgen::prelude::*;

/// Checks whether `file` is a bot that can be loaded. Throws a description if not.
#[wasm_bindgen(js_name = checkBot)]
pub fn check_bot(file: &[u8]) -> Result<(), JsError> {
    load(file).map(drop)
}

fn load(file: &[u8]) -> Result<Vm, JsError> {
    Ok(Vm::from_elf(file)?)
}

/// A match in progress.
#[wasm_bindgen]
pub struct BrowserMatch {
    battle: Match,
}

#[wasm_bindgen]
impl BrowserMatch {
    /// Sets up a match between two ELF files. Throws a description if one is not valid.
    #[wasm_bindgen(constructor)]
    pub fn new(first: &[u8], second: &[u8], seed: u64) -> Result<Self, JsError> {
        Ok(Self {
            battle: Match::new(seed, [load(first)?, load(second)?]),
        })
    }

    /// The walls, row by row from the north: 1 for a wall, 0 for a free tile.
    pub fn walls(&self) -> Vec<u8> {
        let map = self.battle.game().map();
        tiles().map(|pos| u8::from(map.is_wall(pos))).collect()
    }

    /// The situation before the first turn, or after the last one played.
    pub fn current(&self) -> Frame {
        Frame::new(&self.battle, None)
    }

    /// Plays the next turn and returns the situation after it, or `undefined` if the match
    /// is over.
    pub fn step(&mut self) -> Option<Frame> {
        let report = self.battle.step()?;
        Some(Frame::new(&self.battle, Some(report)))
    }

    /// 0 for a draw, 1 or 2 for the number of the winner, `undefined` while still playing.
    pub fn outcome(&self) -> Option<u8> {
        self.battle.game().outcome().map(|outcome| match outcome {
            Outcome::Draw => 0,
            Outcome::Win(Player::One) => 1,
            Outcome::Win(Player::Two) => 2,
        })
    }

    /// The replay file, identical to the one `arena-cli` writes, or `undefined` while
    /// still playing.
    pub fn replay(&self) -> Option<Vec<u8>> {
        Some(self.battle.replay()?.to_bytes())
    }
}

/// Everything needed to draw one turn.
///
/// The methods take a player number and return `undefined` if it is not 0 or 1.
#[wasm_bindgen]
pub struct Frame {
    turn: u16,
    players: [PlayerFrame; 2],
}

struct PlayerFrame {
    tank: [u8; 4],
    action: Option<u8>,
    log: String,
    fuel_left: Option<u32>,
    shot: Option<[u8; 3]>,
    crash: Option<String>,
    visible: Vec<u8>,
}

impl Frame {
    fn new(battle: &Match, report: Option<TurnReport>) -> Self {
        let player = |player: Player| {
            let game = battle.game();
            let (tank, _) = game.tanks_seen_by(player);
            let [first_crash, second_crash] = battle.crashes();
            let crash = match player {
                Player::One => first_crash,
                Player::Two => second_crash,
            };
            let turn = report.as_ref().map(|report| {
                let [first_log, second_log] = &report.logs;
                let [first_action, second_action] = report.actions;
                let [first_shot, second_shot] = report.shots;
                let [first_fuel, second_fuel] = report.fuel_left;
                match player {
                    Player::One => (first_action, first_log, first_shot, first_fuel),
                    Player::Two => (second_action, second_log, second_shot, second_fuel),
                }
            });
            PlayerFrame {
                tank: [tank.pos.x, tank.pos.y, tank.direction as u8, tank.health],
                action: turn.map(|(action, ..)| action as u8),
                log: turn.map(|(_, log, ..)| log.clone()).unwrap_or_default(),
                fuel_left: turn.map(|(.., fuel)| u32::try_from(fuel).unwrap_or(u32::MAX)),
                shot: turn
                    .and_then(|(_, _, shot, _)| shot)
                    .map(|shot| [shot.end.x, shot.end.y, u8::from(shot.hit)]),
                crash: crash.map(|crash| format!("{} in turn {}", crash.reason, crash.turn)),
                visible: tiles()
                    .map(|pos| u8::from(game.can_see(player, pos)))
                    .collect(),
            }
        };
        Self {
            turn: battle.game().turns_played(),
            players: [player(Player::One), player(Player::Two)],
        }
    }

    fn player(&self, player: usize) -> Option<&PlayerFrame> {
        self.players.get(player)
    }
}

#[wasm_bindgen]
impl Frame {
    /// The number of turns played.
    #[wasm_bindgen(getter)]
    pub fn turn(&self) -> u16 {
        self.turn
    }

    /// `[x, y, direction, health]`; directions are 0 north, 1 east, 2 south, 3 west.
    pub fn tank(&self, player: usize) -> Option<Vec<u8>> {
        Some(self.player(player)?.tank.to_vec())
    }

    /// The action number, or `undefined` before the first turn.
    pub fn action(&self, player: usize) -> Option<u8> {
        self.player(player)?.action
    }

    /// Text logged in this turn. It comes from the bot, so show it as plain text only.
    pub fn log(&self, player: usize) -> Option<String> {
        Some(self.player(player)?.log.clone())
    }

    /// Instructions left when the turn ended, or `undefined` before the first turn.
    #[wasm_bindgen(js_name = fuelLeft)]
    pub fn fuel_left(&self, player: usize) -> Option<u32> {
        self.player(player)?.fuel_left
    }

    /// `[x, y, hit]` with the tile where the shot ended, or `undefined` if none was fired.
    pub fn shot(&self, player: usize) -> Option<Vec<u8>> {
        Some(self.player(player)?.shot?.to_vec())
    }

    /// Why and when the bot crashed, or `undefined` if it has not.
    pub fn crash(&self, player: usize) -> Option<String> {
        self.player(player)?.crash.clone()
    }

    /// Tiles in view, in the same order as the walls: 1 if visible.
    pub fn visible(&self, player: usize) -> Option<Vec<u8>> {
        Some(self.player(player)?.visible.clone())
    }
}

fn tiles() -> impl Iterator<Item = Pos> {
    (0..MAP_SIZE).flat_map(|y| (0..MAP_SIZE).map(move |x| Pos { x, y }))
}
