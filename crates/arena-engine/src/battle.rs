//! Plays a match turn by turn.

use rv_core::Vm;

use crate::{Action, Bot, Crash, Game, MatchResult, Player, Replay, Shot, Turn};

/// A match in progress between two bots.
///
/// The same seed and the same bots always give exactly the same match. A bot that crashes
/// keeps its tank, which then waits until the match is over.
pub struct Match {
    seed: u64,
    game: Game,
    bots: [Bot; 2],
    turns: Vec<Turn>,
    crashes: [Option<Crash>; 2],
}

/// What happened in one turn, beyond what the replay stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnReport {
    pub actions: [Action; 2],
    pub logs: [String; 2],
    pub shots: [Option<Shot>; 2],
    /// Instructions each bot had left when its turn ended.
    pub fuel_left: [u64; 2],
}

impl Match {
    /// Sets up a match between two freshly loaded bots.
    pub fn new(seed: u64, bots: [Vm; 2]) -> Self {
        let [first, second] = bots;
        Self {
            seed,
            game: Game::new(seed),
            bots: [
                Bot::new(first, seed, Player::One),
                Bot::new(second, seed, Player::Two),
            ],
            turns: Vec::new(),
            crashes: [None; 2],
        }
    }

    /// The situation after the last turn.
    pub fn game(&self) -> &Game {
        &self.game
    }

    /// When and why each bot crashed, if it did.
    pub fn crashes(&self) -> [Option<Crash>; 2] {
        self.crashes
    }

    /// Plays the next turn, or returns `None` if the match is over.
    pub fn step(&mut self) -> Option<TurnReport> {
        if self.game.outcome().is_some() {
            return None;
        }
        // Both bots see the same moment; neither learns what the other is about to do.
        let [first, second] = &mut self.bots;
        let first_turn = first.take_turn(&self.game.turn_state(Player::One));
        let second_turn = second.take_turn(&self.game.turn_state(Player::Two));

        let actions = [first_turn.action, second_turn.action];
        let logs = [first_turn.log, second_turn.log];
        let shots = self.game.step(actions);
        self.turns.push(Turn {
            actions,
            logs: logs.clone(),
        });
        for (crash, bot) in self.crashes.iter_mut().zip(&self.bots) {
            if crash.is_none() {
                *crash = bot.crash().map(|reason| Crash {
                    turn: self.game.turns_played(),
                    reason,
                });
            }
        }
        Some(TurnReport {
            actions,
            logs,
            shots,
            fuel_left: [first_turn.fuel_left, second_turn.fuel_left],
        })
    }

    /// Returns the record of the match, or `None` if it is not over yet.
    pub fn replay(&self) -> Option<Replay> {
        Some(Replay {
            seed: self.seed,
            turns: self.turns.clone(),
            result: MatchResult {
                outcome: self.game.outcome()?,
                health: self.game.tanks().map(|tank| tank.health),
                crashes: self.crashes,
            },
        })
    }
}

/// Plays a whole match between two freshly loaded bots.
pub fn play(seed: u64, bots: [Vm; 2]) -> Replay {
    let mut battle = Match::new(seed, bots);
    loop {
        if let Some(replay) = battle.replay() {
            return replay;
        }
        battle.step();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::bot::tests::{call, vm};
    use crate::{CrashReason, MAX_TURNS};

    fn bots() -> [Vm; 2] {
        // Yields `TurnLeft` once and then runs into an undefined instruction; the other
        // bot makes an undefined call.
        [vm(&call(1, 2, 0)), vm(&call(99, 0, 0))]
    }

    #[test]
    fn stepping_gives_the_same_replay_as_playing_at_once() {
        let mut battle = Match::new(7, bots());
        let mut steps = 0;
        while battle.step().is_some() {
            steps += 1;
            assert_eq!(battle.game().turns_played(), steps);
            assert_eq!(battle.replay().is_some(), steps == MAX_TURNS);
        }
        assert_eq!(steps, MAX_TURNS);
        assert_eq!(battle.replay().unwrap(), play(7, bots()));
    }

    #[test]
    fn reports_contain_actions_fuel_and_crashes() {
        let mut battle = Match::new(7, bots());
        let report = battle.step().unwrap();
        assert_eq!(report.actions, [Action::TurnLeft, Action::Wait]);
        // Both bots executed the 7 instructions of one call.
        assert_eq!(report.fuel_left, [1_000_000 - 7; 2]);
        assert_eq!(report.shots, [None, None]);
        let crash = |turn, reason| Some(Crash { turn, reason });
        let unknown_call = crash(1, CrashReason::UnknownCall);
        assert_eq!(battle.crashes(), [None, unknown_call]);

        let report = battle.step().unwrap();
        assert_eq!(report.actions, [Action::Wait, Action::Wait]);
        // A bot that has already crashed does not run, so it has no budget.
        assert_eq!(report.fuel_left, [100_000, 0]);
        let illegal = crash(2, CrashReason::IllegalInstruction);
        assert_eq!(battle.crashes(), [illegal, unknown_call]);
    }
}
