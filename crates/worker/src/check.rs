use std::error::Error;

use arena_engine::{Outcome, Player, Replay};
use arena_store::MatchReport;

/// Checks a replay from the runner and returns what it says about the match.
///
/// Untrusted bots ran where the replay comes from, so nothing in it is taken for granted. It
/// must be a well-formed replay of this match, and its result must follow from its actions
/// by the rules of the game. No bot is run for this.
///
/// This cannot show whether the bots really chose these actions. Only playing the match
/// again can do that; see `arena-cli verify`.
pub fn check_replay(
    seed: u64,
    data: &[u8],
) -> Result<MatchReport<'_>, Box<dyn Error + Send + Sync>> {
    let replay = Replay::from_bytes(data)?;
    if replay.seed != seed {
        return Err("the replay belongs to another match".into());
    }
    replay.verify()?;
    let result = &replay.result;
    Ok(MatchReport {
        outcome: match result.outcome {
            Outcome::Draw => 0,
            Outcome::Win(Player::One) => 1,
            Outcome::Win(Player::Two) => 2,
        },
        turns: i32::try_from(replay.turns.len())?,
        health: result.health.map(i16::from),
        crashes: result
            .crashes
            .map(|crash| crash.map(|crash| format!("{} in turn {}", crash.reason, crash.turn))),
        replay: data,
    })
}
