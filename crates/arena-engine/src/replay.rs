//! Plays matches, and records, stores and verifies them.

use std::fmt;

use rv_core::Vm;

use crate::bot::{MAX_LOG_BYTES, sanitize};
use crate::{Action, Bot, CrashReason, Game, MAX_TURNS, Outcome, Player};

/// What both players did in one turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub actions: [Action; 2],
    pub logs: [String; 2],
}

/// When and why a bot crashed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crash {
    /// The turn in which it happened, starting at 1.
    pub turn: u16,
    pub reason: CrashReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchResult {
    pub outcome: Outcome,
    /// Remaining health of both tanks.
    pub health: [u8; 2],
    pub crashes: [Option<Crash>; 2],
}

/// A complete record of a match.
///
/// The map and all positions follow from the seed and the actions, so they are not stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    pub seed: u64,
    pub turns: Vec<Turn>,
    pub result: MatchResult,
}

/// Plays a match between two freshly loaded bots.
///
/// The same seed and the same bots always give exactly the same replay. A bot that
/// crashes keeps its tank, which then waits until the match is over.
pub fn play(seed: u64, bots: [Vm; 2]) -> Replay {
    let [first, second] = bots;
    let mut first = Bot::new(first, seed, Player::One);
    let mut second = Bot::new(second, seed, Player::Two);
    let mut game = Game::new(seed);
    let mut turns = Vec::new();
    let mut crashes = [None; 2];

    let outcome = loop {
        if let Some(outcome) = game.outcome() {
            break outcome;
        }
        // Both bots see the same moment; neither learns what the other is about to do.
        let first_turn = first.take_turn(&game.turn_state(Player::One));
        let second_turn = second.take_turn(&game.turn_state(Player::Two));
        let actions = [first_turn.action, second_turn.action];
        game.step(actions);
        turns.push(Turn {
            actions,
            logs: [first_turn.log, second_turn.log],
        });

        for (crash, bot) in crashes.iter_mut().zip([&first, &second]) {
            if crash.is_none() {
                *crash = bot.crash().map(|reason| Crash {
                    turn: game.turns_played(),
                    reason,
                });
            }
        }
    };

    Replay {
        seed,
        turns,
        result: MatchResult {
            outcome,
            health: game.tanks().map(|tank| tank.health),
            crashes,
        },
    }
}

/// Why a replay is not a correct record of a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyError {
    /// The recorded turns end before the match is decided.
    Unfinished,
    /// Turns are recorded after the match was decided.
    ExtraTurns,
    /// The recorded result does not follow from the recorded actions.
    WrongResult,
    /// A bot acted or logged after its recorded crash, or the crash turn does not exist.
    InconsistentCrash,
    /// The given bots choose a different action in this turn.
    DifferentAction { turn: usize },
    /// The given bots log a different text in this turn.
    DifferentLog { turn: usize },
    /// The given bots crash differently.
    DifferentCrash,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unfinished => write!(f, "the recorded match is not finished"),
            Self::ExtraTurns => write!(f, "turns are recorded after the end of the match"),
            Self::WrongResult => write!(f, "the result does not follow from the actions"),
            Self::InconsistentCrash => write!(f, "the recorded crash is inconsistent"),
            Self::DifferentAction { turn } => {
                write!(f, "the bots choose a different action in turn {turn}")
            }
            Self::DifferentLog { turn } => {
                write!(f, "the bots log a different text in turn {turn}")
            }
            Self::DifferentCrash => write!(f, "the bots crash differently"),
        }
    }
}

impl std::error::Error for VerifyError {}

impl Replay {
    /// Plays the recorded actions again and checks that they lead to the recorded result.
    ///
    /// This does not show that particular bots chose these actions; see
    /// [`Replay::verify_with_bots`].
    pub fn verify(&self) -> Result<(), VerifyError> {
        let mut game = Game::new(self.seed);
        for turn in &self.turns {
            if game.outcome().is_some() {
                return Err(VerifyError::ExtraTurns);
            }
            game.step(turn.actions);
        }
        let outcome = game.outcome().ok_or(VerifyError::Unfinished)?;
        let health = game.tanks().map(|tank| tank.health);
        if outcome != self.result.outcome || health != self.result.health {
            return Err(VerifyError::WrongResult);
        }

        let [first_crash, second_crash] = self.result.crashes;
        let is_consistent = |crash: Option<Crash>, activity: fn(&Turn) -> (Action, &str)| {
            let Some(crash) = crash else { return true };
            let exists = (1..=self.turns.len()).contains(&usize::from(crash.turn));
            exists
                && (1u16..).zip(&self.turns).all(|(number, turn)| {
                    let (action, log) = activity(turn);
                    (number < crash.turn || action == Action::Wait)
                        && (number <= crash.turn || log.is_empty())
                })
        };
        let first_ok = is_consistent(first_crash, |turn| {
            let Turn { actions, logs } = turn;
            (actions[0], &logs[0])
        });
        let second_ok = is_consistent(second_crash, |turn| {
            let Turn { actions, logs } = turn;
            (actions[1], &logs[1])
        });
        if first_ok && second_ok {
            Ok(())
        } else {
            Err(VerifyError::InconsistentCrash)
        }
    }

    /// Plays the whole match again with `bots` and checks that every action, every log and
    /// the result are identical.
    ///
    /// Success means that these bots produce this match. Different bots that happen to
    /// behave the same way in it cannot be told apart.
    pub fn verify_with_bots(&self, bots: [Vm; 2]) -> Result<(), VerifyError> {
        self.verify()?;
        let actual = play(self.seed, bots);
        for (turn, (expected, actual)) in (1..).zip(self.turns.iter().zip(&actual.turns)) {
            if expected.actions != actual.actions {
                return Err(VerifyError::DifferentAction { turn });
            }
            if expected.logs != actual.logs {
                return Err(VerifyError::DifferentLog { turn });
            }
        }
        if self.result.crashes != actual.result.crashes {
            return Err(VerifyError::DifferentCrash);
        }
        // Equal actions lead to an equal result, so this only guards against mistakes above.
        if *self != actual {
            return Err(VerifyError::WrongResult);
        }
        Ok(())
    }
}

// File format, all numbers little-endian:
//
//   magic "BARP", version u16, seed u64, number of turns u16
//   per turn: action u8 of both players, then both logs as length u16 + UTF-8 text
//   outcome u8, health u8 of both tanks
//   per player: crash turn u16 (0 if none), crash reason u8

const MAGIC: [u8; 4] = *b"BARP";
const FORMAT_VERSION: u16 = 1;
/// Sanitizing can turn one byte into a three-byte replacement character.
const MAX_STORED_LOG: usize = 3 * MAX_LOG_BYTES as usize;

const OUTCOMES: [(u8, Outcome); 3] = [
    (0, Outcome::Draw),
    (1, Outcome::Win(Player::One)),
    (2, Outcome::Win(Player::Two)),
];

const CRASH_REASONS: [(u8, CrashReason); 7] = [
    (1, CrashReason::IllegalInstruction),
    (2, CrashReason::MemoryFault),
    (3, CrashReason::MisalignedAccess),
    (4, CrashReason::MisalignedFetch),
    (5, CrashReason::Breakpoint),
    (6, CrashReason::UnknownCall),
    (7, CrashReason::InvalidArgument),
];

/// Why a file is not a valid replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayError {
    BadMagic,
    UnsupportedVersion,
    /// The file ends too early.
    Truncated,
    /// The file continues after the end of the replay.
    TrailingData,
    /// A field has a value that the engine never writes.
    InvalidValue,
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadMagic => "not a replay file",
            Self::UnsupportedVersion => "unsupported replay version",
            Self::Truncated => "the replay is truncated",
            Self::TrailingData => "unexpected data after the end of the replay",
            Self::InvalidValue => "the replay contains an invalid value",
        })
    }
}

impl std::error::Error for ReplayError {}

impl Replay {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(FORMAT_VERSION.to_le_bytes());
        out.extend(self.seed.to_le_bytes());
        out.extend((self.turns.len() as u16).to_le_bytes());
        for turn in &self.turns {
            out.extend(turn.actions.map(|action| action as u8));
            for log in &turn.logs {
                out.extend((log.len() as u16).to_le_bytes());
                out.extend(log.as_bytes());
            }
        }
        out.extend(encode(&OUTCOMES, self.result.outcome));
        out.extend(self.result.health);
        for crash in self.result.crashes {
            let (turn, reason) = match crash {
                Some(Crash { turn, reason }) => (turn, encode(&CRASH_REASONS, reason)),
                None => (0, Some(0)),
            };
            out.extend(turn.to_le_bytes());
            out.extend(reason);
        }
        out
    }

    /// Decodes a replay file. Anything the engine would not have written is rejected.
    ///
    /// This checks the format only; use [`Replay::verify`] to check the match itself.
    pub fn from_bytes(file: &[u8]) -> Result<Self, ReplayError> {
        let mut reader = Reader(file);
        if reader.array()? != MAGIC {
            return Err(ReplayError::BadMagic);
        }
        if reader.u16()? != FORMAT_VERSION {
            return Err(ReplayError::UnsupportedVersion);
        }
        let seed = u64::from_le_bytes(reader.array()?);
        let turn_count = reader.u16()?;
        if turn_count > MAX_TURNS {
            return Err(ReplayError::InvalidValue);
        }
        let turns = (0..turn_count)
            .map(|_| {
                Ok(Turn {
                    actions: [reader.action()?, reader.action()?],
                    logs: [reader.log()?, reader.log()?],
                })
            })
            .collect::<Result<_, _>>()?;
        let result = MatchResult {
            outcome: decode(&OUTCOMES, reader.u8()?)?,
            health: reader.array()?,
            crashes: [reader.crash()?, reader.crash()?],
        };
        if !reader.0.is_empty() {
            return Err(ReplayError::TrailingData);
        }
        Ok(Self {
            seed,
            turns,
            result,
        })
    }
}

fn encode<T: Copy + PartialEq>(table: &[(u8, T)], value: T) -> Option<u8> {
    let entry = table.iter().find(|(_, candidate)| *candidate == value);
    entry.map(|(code, _)| *code)
}

fn decode<T: Copy>(table: &[(u8, T)], code: u8) -> Result<T, ReplayError> {
    let entry = table.iter().find(|(candidate, _)| *candidate == code);
    entry
        .map(|(_, value)| *value)
        .ok_or(ReplayError::InvalidValue)
}

/// Takes values from the front of a file.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], ReplayError> {
        let (taken, rest) = self.0.split_at_checked(len).ok_or(ReplayError::Truncated)?;
        self.0 = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], ReplayError> {
        self.take(N)?.try_into().map_err(|_| ReplayError::Truncated)
    }

    fn u8(&mut self) -> Result<u8, ReplayError> {
        self.array().map(u8::from_le_bytes)
    }

    fn u16(&mut self) -> Result<u16, ReplayError> {
        self.array().map(u16::from_le_bytes)
    }

    fn action(&mut self) -> Result<Action, ReplayError> {
        Action::from_number(self.u8()?.into()).ok_or(ReplayError::InvalidValue)
    }

    fn log(&mut self) -> Result<String, ReplayError> {
        let len = usize::from(self.u16()?);
        if len > MAX_STORED_LOG {
            return Err(ReplayError::InvalidValue);
        }
        let text = str::from_utf8(self.take(len)?).map_err(|_| ReplayError::InvalidValue)?;
        // A tampered file must not bring back characters that were filtered out.
        if sanitize(text) != text {
            return Err(ReplayError::InvalidValue);
        }
        Ok(text.to_owned())
    }

    fn crash(&mut self) -> Result<Option<Crash>, ReplayError> {
        match (self.u16()?, self.u8()?) {
            (0, 0) => Ok(None),
            (0, _) => Err(ReplayError::InvalidValue),
            (turn, code) => Ok(Some(Crash {
                turn,
                reason: decode(&CRASH_REASONS, code)?,
            })),
        }
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::bot::tests::{ECALL, LOOP_FOREVER, call, vm};

    const YIELD: u32 = 1;
    const LOG: u32 = 4;
    const MV_A0_S0: u32 = 0x0004_0513;
    const MV_S0_A0: u32 = 0x0005_0413;

    /// `jal x0, offset` from the end of `code` back to its start.
    fn repeat(mut code: Vec<u32>) -> Vec<u32> {
        let offset = (code.len() as u32 * 4).wrapping_neg();
        let imm = (offset >> 20 & 1) << 31
            | (offset >> 1 & 0x3FF) << 21
            | (offset >> 11 & 1) << 20
            | (offset >> 12 & 0xFF) << 12;
        code.push(imm | 0x6F);
        code
    }

    /// Repeats one action in every turn.
    fn always(action: u32) -> Vm {
        vm(&repeat(call(YIELD, action, 0)))
    }

    /// Chooses among the first four actions at random.
    fn random() -> Vm {
        vm(&repeat(
            [
                call(3, 0, 0),
                vec![MV_S0_A0, 0x0034_7413], // andi s0, s0, 3
                call(YIELD, 0, 0)[..6].to_vec(),
                vec![MV_A0_S0, ECALL],
            ]
            .concat(),
        ))
    }

    /// Logs three zero bytes, then crashes with an undefined call.
    fn crasher() -> Vm {
        vm(&[call(LOG, 0x2_0000, 3), call(99, 0, 0)].concat())
    }

    #[test]
    fn idle_bots_draw_at_the_turn_limit() {
        let replay = play(1, [always(0), always(0)]);
        assert_eq!(replay.turns.len(), 500);
        assert_eq!(replay.result.outcome, Outcome::Draw);
        assert_eq!(replay.result.health, [3, 3]);
        assert_eq!(replay.result.crashes, [None, None]);
        assert_eq!(replay.verify(), Ok(()));
    }

    #[test]
    fn same_seed_and_bots_give_an_identical_replay() {
        let first = play(5, [random(), random()]);
        let second = play(5, [random(), random()]);
        assert_eq!(first, second);
        assert_eq!(first.to_bytes(), second.to_bytes());
        // The two bots run the same code but must not make the same choices.
        assert!(first.turns.iter().any(|t| t.actions[0] != t.actions[1]));
        assert_ne!(first.turns, play(6, [random(), random()]).turns);
    }

    #[test]
    fn endless_loop_does_not_block_the_match() {
        let replay = play(1, [vm(&[LOOP_FOREVER]), always(2)]);
        assert_eq!(replay.turns.len(), 500);
        assert!(
            replay
                .turns
                .iter()
                .all(|t| t.actions == [Action::Wait, Action::TurnLeft])
        );
        assert_eq!(replay.result.crashes, [None, None]);
    }

    #[test]
    fn crashed_bot_does_not_end_the_match() {
        let replay = play(1, [always(2), crasher()]);
        assert_eq!(replay.turns.len(), 500);
        let crash = Crash {
            turn: 1,
            reason: CrashReason::UnknownCall,
        };
        assert_eq!(replay.result.crashes, [None, Some(crash)]);
        assert!(
            replay
                .turns
                .iter()
                .all(|t| t.actions[0] == Action::TurnLeft)
        );
        assert_eq!(replay.turns[0].logs[1], "\u{FFFD}".repeat(3));
        assert_eq!(replay.verify(), Ok(()));
    }

    #[test]
    fn verify_rejects_tampered_replays() {
        let original = play(1, [always(2), crasher()]);
        let tampered = |change: fn(&mut Replay)| {
            let mut replay = original.clone();
            change(&mut replay);
            replay.verify()
        };
        assert_eq!(
            tampered(|r| r.result.outcome = Outcome::Win(Player::One)),
            Err(VerifyError::WrongResult)
        );
        assert_eq!(
            tampered(|r| r.result.health = [3, 2]),
            Err(VerifyError::WrongResult)
        );
        assert_eq!(
            tampered(|r| drop(r.turns.pop())),
            Err(VerifyError::Unfinished)
        );
        assert_eq!(
            tampered(|r| r.turns.push(r.turns[0].clone())),
            Err(VerifyError::ExtraTurns)
        );
        for change in [
            (|r| r.turns[9].actions[1] = Action::TurnLeft) as fn(&mut Replay),
            |r| r.turns[9].logs[1] = "still alive".into(),
            |r| r.result.crashes[0] = r.result.crashes[1],
            |r| r.result.crashes[1].as_mut().unwrap().turn = 501,
            |r| r.result.crashes[1].as_mut().unwrap().turn = 0,
        ] {
            assert_eq!(tampered(change), Err(VerifyError::InconsistentCrash));
        }
    }

    #[test]
    fn verify_with_the_original_bots_succeeds() {
        let replay = play(3, [random(), crasher()]);
        assert_eq!(replay.verify_with_bots([random(), crasher()]), Ok(()));
    }

    #[test]
    fn verify_rejects_a_replay_recorded_with_another_bot() {
        let replay = play(3, [always(2), always(3)]);
        // The record itself is sound, but these bots did not play it.
        assert_eq!(replay.verify(), Ok(()));
        for bots in [
            [always(2), always(2)],
            [always(3), always(2)],
            [random(), always(3)],
        ] {
            assert!(matches!(
                replay.verify_with_bots(bots),
                Err(VerifyError::DifferentAction { .. })
            ));
        }
    }

    #[test]
    fn verify_with_bots_compares_logs_and_crashes() {
        let replay = play(3, [always(0), crasher()]);
        // Both replacements wait in every turn, like a crashed bot.
        let other_crash = vm(&call(99, 0, 0));
        assert_eq!(
            replay.verify_with_bots([always(0), other_crash]),
            Err(VerifyError::DifferentLog { turn: 1 })
        );
        let invalid_action = vm(&[call(LOG, 0x2_0000, 3), call(YIELD, 99, 0)].concat());
        assert_eq!(
            replay.verify_with_bots([always(0), invalid_action]),
            Err(VerifyError::DifferentCrash)
        );
    }

    #[test]
    fn files_round_trip() {
        for replay in [
            play(1, [always(0), crasher()]),
            play(u64::MAX, [random(), random()]),
        ] {
            assert_eq!(Replay::from_bytes(&replay.to_bytes()), Ok(replay));
        }
    }

    #[test]
    fn malformed_files_are_rejected() {
        let file = play(1, [always(0), crasher()]).to_bytes();
        for len in 0..file.len() {
            assert_eq!(
                Replay::from_bytes(&file[..len]),
                Err(ReplayError::Truncated)
            );
        }
        let patched = |offset: usize, value: u8| {
            let mut file = file.clone();
            file[offset] = value;
            Replay::from_bytes(&file).err()
        };
        let end = file.len();
        assert_eq!(patched(0, b'X'), Some(ReplayError::BadMagic));
        assert_eq!(patched(4, 2), Some(ReplayError::UnsupportedVersion));
        assert_eq!(patched(15, 0xFF), Some(ReplayError::InvalidValue)); // turn count
        assert_eq!(patched(16, 6), Some(ReplayError::InvalidValue)); // action
        assert_eq!(patched(19, 0xFF), Some(ReplayError::InvalidValue)); // log length
        assert_eq!(patched(22, 0xFF), Some(ReplayError::InvalidValue)); // invalid UTF-8
        assert_eq!(patched(end - 9, 3), Some(ReplayError::InvalidValue)); // outcome
        assert_eq!(patched(end - 1, 8), Some(ReplayError::InvalidValue)); // crash reason
        assert_eq!(patched(end - 4, 1), Some(ReplayError::InvalidValue)); // reason without turn

        let mut longer = file.clone();
        longer.push(0);
        assert_eq!(Replay::from_bytes(&longer), Err(ReplayError::TrailingData));
    }

    #[test]
    fn unsafe_log_text_in_a_file_is_rejected() {
        let mut replay = play(1, [always(0), always(0)]);
        replay.turns[0].logs[0] = "\x1b[2J".into();
        assert_eq!(
            Replay::from_bytes(&replay.to_bytes()),
            Err(ReplayError::InvalidValue)
        );
    }

    #[test]
    fn corrupted_files_never_panic() {
        let file = play(2, [random(), crasher()]).to_bytes();
        for offset in (0..64).chain(file.len() - 16..file.len()) {
            for value in [0x00, 0x01, 0x05, 0x7F, 0x80, 0xFF] {
                let mut corrupted = file.clone();
                corrupted[offset] = value;
                if let Ok(replay) = Replay::from_bytes(&corrupted) {
                    let _ = replay.verify();
                }
            }
        }
    }
}
