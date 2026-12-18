//! Runs a bot and answers its calls.
//!
//! A call is an ECALL with the number in `a7` and the arguments from `a0`. The result is
//! returned in `a0`. An undefined number or an invalid argument crashes the bot.
//!
//! | Number | Call | Result |
//! | --- | --- | --- |
//! | 1 | `yield(action)` | 0, at the start of the next turn |
//! | 2 | `get_state(ptr, len)` | bytes written: the smaller of `len` and the state size |
//! | 3 | `random()` | a 32-bit number derived from the match seed |
//! | 4 | `log(ptr, len)` | bytes accepted: less than `len` once the turn's limit is reached |
//! | 5 | `fuel_left()` | the remaining budget of this turn |

use std::fmt;

use rv_core::{Reg, RunOutcome, Trap, Vm};

use crate::rng::Rng;
use crate::{Action, Player};

/// Instruction budget of the first turn, which leaves room for setup work.
const FIRST_TURN_FUEL: u64 = 1_000_000;
/// Instruction budget of every later turn.
const TURN_FUEL: u64 = 100_000;

const CALL_YIELD: u32 = 1;
const CALL_GET_STATE: u32 = 2;
const CALL_RANDOM: u32 = 3;
const CALL_LOG: u32 = 4;
const CALL_FUEL_LEFT: u32 = 5;

/// Largest buffer size accepted by `get_state`. Leaves room for future versions.
const MAX_STATE_BUFFER: u32 = 4096;
/// Bytes a bot may log per turn.
pub(crate) const MAX_LOG_BYTES: u32 = 256;
/// Calls that copy memory cost 1 extra fuel per this many bytes. Otherwise a bot could
/// make the host copy far more data than its instruction budget suggests.
const BYTES_PER_FUEL: u64 = 4;

/// Why a bot was stopped for the rest of the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrashReason {
    IllegalInstruction,
    /// An instruction or a call used memory outside the accessible range.
    MemoryFault,
    MisalignedAccess,
    MisalignedFetch,
    Breakpoint,
    UnknownCall,
    InvalidArgument,
}

impl fmt::Display for CrashReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::IllegalInstruction => "illegal instruction",
            Self::MemoryFault => "memory access out of range",
            Self::MisalignedAccess => "misaligned memory access",
            Self::MisalignedFetch => "jump to a misaligned address",
            Self::Breakpoint => "breakpoint (EBREAK)",
            Self::UnknownCall => "undefined call number",
            Self::InvalidArgument => "invalid call argument",
        })
    }
}

impl From<Trap> for CrashReason {
    fn from(trap: Trap) -> Self {
        match trap {
            Trap::IllegalInstruction => Self::IllegalInstruction,
            Trap::MemoryFault => Self::MemoryFault,
            Trap::MisalignedAccess => Self::MisalignedAccess,
            Trap::MisalignedFetch => Self::MisalignedFetch,
            Trap::Breakpoint => Self::Breakpoint,
        }
    }
}

/// What a bot did in one turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotTurn {
    pub action: Action,
    /// Sanitized text the bot logged; see [`sanitize`].
    pub log: String,
    /// Instructions left when the turn ended. 0 if the bot had already crashed before.
    pub fuel_left: u64,
}

/// A bot taking part in a match.
pub struct Bot {
    vm: Vm,
    rng: Rng,
    next_fuel: u64,
    crash: Option<CrashReason>,
}

impl Bot {
    pub fn new(vm: Vm, seed: u64, player: Player) -> Self {
        // Stream 0 generates the map.
        let stream = match player {
            Player::One => 1,
            Player::Two => 2,
        };
        Self {
            vm,
            rng: Rng::stream(seed, stream),
            next_fuel: FIRST_TURN_FUEL,
            crash: None,
        }
    }

    /// Why the bot crashed, if it did.
    pub fn crash(&self) -> Option<CrashReason> {
        self.crash
    }

    /// Runs the bot until it chooses an action.
    ///
    /// The action is [`Action::Wait`] if the bot runs out of fuel, in which case it
    /// resumes at the same point in the next turn, or if it has crashed.
    pub fn take_turn(&mut self, state: &[u8]) -> BotTurn {
        let mut log = Vec::new();
        let mut action = Action::Wait;
        let mut fuel = 0;
        if self.crash.is_none() {
            fuel = std::mem::replace(&mut self.next_fuel, TURN_FUEL);
            match self.run(state, &mut fuel, &mut log) {
                Ok(chosen) => action = chosen,
                Err(reason) => self.crash = Some(reason),
            }
        }
        BotTurn {
            action,
            log: sanitize(&String::from_utf8_lossy(&log)),
            fuel_left: fuel,
        }
    }

    /// Runs the bot until its turn ends, and keeps `fuel` at the budget that is left.
    fn run(
        &mut self,
        state: &[u8],
        fuel: &mut u64,
        log: &mut Vec<u8>,
    ) -> Result<Action, CrashReason> {
        loop {
            let outcome = self.vm.run(*fuel);
            *fuel = self.vm.fuel_left();
            match outcome {
                RunOutcome::Ecall => {}
                RunOutcome::OutOfFuel => return Ok(Action::Wait),
                RunOutcome::Trap(trap) => return Err(trap.into()),
            }

            let argument = self.vm.reg(Reg::A0);
            let length = self.vm.reg(Reg::A1);
            let result = match self.vm.reg(Reg::A7) {
                CALL_YIELD => {
                    let action =
                        Action::from_number(argument).ok_or(CrashReason::InvalidArgument)?;
                    self.vm.set_reg(Reg::A0, 0);
                    return Ok(action);
                }
                CALL_GET_STATE => {
                    let written = self.write_state(argument, length, state)?;
                    charge(fuel, written);
                    written
                }
                CALL_RANDOM => self.rng.next_u32(),
                CALL_LOG => {
                    let accepted = self.append_log(argument, length, log)?;
                    charge(fuel, accepted);
                    accepted
                }
                CALL_FUEL_LEFT => u32::try_from(*fuel).unwrap_or(u32::MAX),
                _ => return Err(CrashReason::UnknownCall),
            };
            self.vm.set_reg(Reg::A0, result);
        }
    }

    fn write_state(&mut self, addr: u32, len: u32, state: &[u8]) -> Result<u32, CrashReason> {
        if len > MAX_STATE_BUFFER {
            return Err(CrashReason::InvalidArgument);
        }
        // Check the whole buffer, even if the state does not fill it.
        self.vm.read_bytes(addr, len)?;
        let state = state.get(..len as usize).unwrap_or(state);
        self.vm.write_bytes(addr, state)?;
        Ok(state.len() as u32)
    }

    fn append_log(&self, addr: u32, len: u32, log: &mut Vec<u8>) -> Result<u32, CrashReason> {
        if len > MAX_LOG_BYTES {
            return Err(CrashReason::InvalidArgument);
        }
        let text = self.vm.read_bytes(addr, len)?;
        let space = (MAX_LOG_BYTES as usize).saturating_sub(log.len());
        let accepted = text.get(..space).unwrap_or(text);
        log.extend(accepted);
        Ok(accepted.len() as u32)
    }
}

fn charge(fuel: &mut u64, bytes: u32) {
    *fuel = fuel.saturating_sub(u64::from(bytes).div_ceil(BYTES_PER_FUEL));
}

/// Makes logged text safe to print.
///
/// Control characters other than line breaks could change the terminal of whoever watches
/// the match, and bidirectional formatting could disguise text, so both are replaced.
pub(crate) fn sanitize(text: &str) -> String {
    let is_unsafe = |c: char| {
        (c.is_control() && c != '\n')
            || matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
    };
    text.replace(is_unsafe, "\u{FFFD}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;
    use rv_core::{Cpu, Memory};

    pub const ECALL: u32 = 0x0000_0073;
    const EBREAK: u32 = 0x0010_0073;
    /// `jal x0, 0`
    pub const LOOP_FOREVER: u32 = 0x0000_006F;

    const A0: u32 = 10;
    const A1: u32 = 11;
    const A7: u32 = 17;
    const S0: u32 = 8;

    const DATA: u32 = 0x0002_0000;
    const STATE: [u8; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

    /// Encodes instructions that load any 32-bit constant.
    fn li(rd: u32, value: u32) -> [u32; 2] {
        let upper = value.wrapping_add(0x800) & 0xFFFF_F000;
        let lower = value & 0xFFF;
        [
            upper | rd << 7 | 0x37,
            lower << 20 | rd << 15 | rd << 7 | 0x13,
        ]
    }

    /// Encodes `addi rd, rs, 0`.
    fn mv(rd: u32, rs: u32) -> u32 {
        rs << 15 | rd << 7 | 0x13
    }

    /// Encodes a call with constant arguments.
    pub fn call(number: u32, a0: u32, a1: u32) -> Vec<u32> {
        let mut code = [li(A0, a0), li(A1, a1), li(A7, number)].concat();
        code.push(ECALL);
        code
    }

    pub fn vm(program: &[u32]) -> Vm {
        let mut mem = Memory::new();
        let code: Vec<u8> = program.iter().flat_map(|word| word.to_le_bytes()).collect();
        mem.write_bytes(Memory::PROGRAM_BASE, &code).unwrap();
        Vm::new(Cpu::new(Memory::PROGRAM_BASE), mem)
    }

    fn bot(parts: &[Vec<u32>]) -> Bot {
        Bot::new(vm(&parts.concat()), 1, Player::One)
    }

    /// Runs the calls, then yields `Fire`, and returns the bot with its turn.
    fn run(parts: &[Vec<u32>]) -> (Bot, BotTurn) {
        let mut bot = bot(&[parts, &[call(CALL_YIELD, 4, 0)]].concat());
        let turn = bot.take_turn(&STATE);
        (bot, turn)
    }

    /// Makes a call, saves its result in s0, and returns that after the bot has yielded.
    fn result_of(number: u32, a0: u32, a1: u32) -> (Bot, u32) {
        let (bot, turn) = run(&[call(number, a0, a1), vec![mv(S0, A0)]]);
        assert_eq!(bot.crash(), None);
        assert_eq!(turn.action, Action::Fire);
        let result = bot.vm.reg(Reg::S0);
        (bot, result)
    }

    #[track_caller]
    fn assert_crashes(number: u32, a0: u32, a1: u32, reason: CrashReason) {
        let (mut bot, turn) = run(&[call(number, a0, a1)]);
        assert_eq!(bot.crash(), Some(reason));
        assert_eq!(turn.action, Action::Wait);
        // It stays crashed.
        assert_eq!(bot.take_turn(&STATE).action, Action::Wait);
        assert_eq!(bot.crash(), Some(reason));
    }

    /// Accessible addresses end here.
    const END: u32 = Memory::STACK_TOP;

    #[test]
    fn yield_returns_each_action_and_resumes_after_it() {
        let parts: Vec<_> = (0..6).map(|action| call(CALL_YIELD, action, 0)).collect();
        let mut bot = bot(&parts);
        for action in 0..6 {
            let turn = bot.take_turn(&STATE);
            assert_eq!(Some(turn.action), Action::from_number(action));
            assert_eq!(bot.vm.reg(Reg::A0), 0);
        }
    }

    #[test]
    fn yield_rejects_undefined_actions() {
        for action in [6, u32::MAX] {
            assert_crashes(CALL_YIELD, action, 0, CrashReason::InvalidArgument);
        }
    }

    #[test]
    fn get_state_writes_the_state() {
        // A buffer of the exact size, and a larger one from a future SDK.
        for len in [10, 4096] {
            let (bot, written) = result_of(CALL_GET_STATE, DATA, len);
            assert_eq!(written, 10);
            assert_eq!(bot.vm.read_bytes(DATA, 10), Ok(&STATE[..]));
        }
    }

    #[test]
    fn get_state_never_writes_past_a_short_buffer() {
        let (bot, written) = result_of(CALL_GET_STATE, DATA, 3);
        assert_eq!(written, 3);
        assert_eq!(bot.vm.read_bytes(DATA, 5), Ok(&[1, 2, 3, 0, 0][..]));
        assert_eq!(result_of(CALL_GET_STATE, 0, 0).1, 0);
    }

    #[test]
    fn get_state_rejects_invalid_buffers() {
        for (addr, len) in [(0, 10), (END - 9, 10), (u32::MAX, 10), (END - 10, 11)] {
            assert_crashes(CALL_GET_STATE, addr, len, CrashReason::MemoryFault);
        }
        for len in [4097, u32::MAX] {
            assert_crashes(CALL_GET_STATE, DATA, len, CrashReason::InvalidArgument);
        }
    }

    #[test]
    fn random_depends_on_seed_and_player_only() {
        let first_number = |seed, player| {
            let code = [call(CALL_RANDOM, 0, 0), vec![mv(S0, A0), LOOP_FOREVER]].concat();
            let mut bot = Bot::new(vm(&code), seed, player);
            bot.take_turn(&STATE);
            bot.vm.reg(Reg::S0)
        };
        let number = first_number(1, Player::One);
        assert_eq!(number, first_number(1, Player::One));
        assert_ne!(number, first_number(1, Player::Two));
        assert_ne!(number, first_number(2, Player::One));
    }

    #[test]
    fn log_collects_text_for_the_current_turn() {
        let log = call(CALL_LOG, DATA, 3);
        let mut bot = bot(&[
            log.clone(),
            log.clone(),
            call(CALL_YIELD, 0, 0),
            log,
            call(CALL_YIELD, 0, 0),
        ]);
        bot.vm.write_bytes(DATA, b"hi\n").unwrap();
        assert_eq!(bot.take_turn(&STATE).log, "hi\nhi\n");
        assert_eq!(bot.take_turn(&STATE).log, "hi\n");
    }

    #[test]
    fn log_is_cut_off_at_the_turn_limit() {
        let mut bot = bot(&[
            call(CALL_LOG, DATA, 200),
            call(CALL_LOG, DATA, 200),
            vec![mv(S0, A0)],
            call(CALL_YIELD, 0, 0),
        ]);
        bot.vm.write_bytes(DATA, &[b'x'; 200]).unwrap();
        assert_eq!(bot.take_turn(&STATE).log, "x".repeat(256));
        assert_eq!(bot.vm.reg(Reg::S0), 56);
    }

    #[test]
    fn log_rejects_invalid_buffers() {
        for (addr, len) in [(0, 1), (END, 1), (END - 255, 256), (u32::MAX, 2)] {
            assert_crashes(CALL_LOG, addr, len, CrashReason::MemoryFault);
        }
        for len in [257, u32::MAX] {
            assert_crashes(CALL_LOG, DATA, len, CrashReason::InvalidArgument);
        }
        assert_eq!(result_of(CALL_LOG, 0, 0).1, 0);
        assert_eq!(result_of(CALL_LOG, DATA, 256).1, 256);
    }

    #[test]
    fn logged_text_is_sanitized() {
        assert_eq!(sanitize("a\tb\r\nü"), "a\u{FFFD}b\u{FFFD}\nü");
        assert_eq!(
            sanitize("\x1b[2J\u{9b}\u{202E}"),
            "\u{FFFD}[2J\u{FFFD}\u{FFFD}"
        );
        let mut bot = bot(&[call(CALL_LOG, DATA, 2), call(CALL_YIELD, 0, 0)]);
        bot.vm.write_bytes(DATA, &[0xFF, 0x1B]).unwrap();
        assert_eq!(bot.take_turn(&STATE).log, "\u{FFFD}\u{FFFD}");
    }

    #[test]
    fn fuel_left_reports_the_budget_of_the_turn() {
        let fuel_left = [call(CALL_FUEL_LEFT, 0, 0), vec![mv(S0, A0)]].concat();
        let end_turn = call(CALL_YIELD, 0, 0);
        let mut bot = bot(&[fuel_left.clone(), end_turn.clone(), fuel_left, end_turn]);
        bot.take_turn(&STATE);
        // A call takes 7 instructions.
        assert_eq!(bot.vm.reg(Reg::S0), 1_000_000 - 7);
        bot.take_turn(&STATE);
        assert_eq!(bot.vm.reg(Reg::S0), 100_000 - 7);
    }

    #[test]
    fn copying_calls_cost_extra_fuel() {
        for (number, len, cost) in [(CALL_GET_STATE, 10, 3), (CALL_LOG, 256, 64)] {
            let (bot, _) = run(&[
                call(number, DATA, len),
                call(CALL_FUEL_LEFT, 0, 0),
                vec![mv(S0, A0)],
            ]);
            assert_eq!(bot.vm.reg(Reg::S0), 1_000_000 - 2 * 7 - cost);
        }
    }

    #[test]
    fn undefined_calls_crash() {
        for number in [0, 6, 93, u32::MAX] {
            assert_crashes(number, 0, 0, CrashReason::UnknownCall);
        }
    }

    #[test]
    fn traps_crash_and_keep_the_log() {
        let mut bot = bot(&[call(CALL_LOG, DATA, 2), vec![EBREAK]]);
        bot.vm.write_bytes(DATA, b"ok").unwrap();
        let turn = bot.take_turn(&STATE);
        assert_eq!((turn.action, turn.log.as_str()), (Action::Wait, "ok"));
        assert_eq!(bot.crash(), Some(CrashReason::Breakpoint));
        assert_eq!(bot.take_turn(&STATE).log, "");
    }

    #[test]
    fn out_of_fuel_waits_and_resumes_in_the_next_turn() {
        // Counts down from 600,000 with two instructions per step, then fires. That takes
        // the first turn (1,000,000) and two more (100,000 each).
        let count_down = vec![0xFFF4_0413, 0xFE04_1EE3]; // addi s0, s0, -1 ; bne s0, x0, -4
        let mut bot = bot(&[li(S0, 600_000).to_vec(), count_down, call(CALL_YIELD, 4, 0)]);
        let actions: Vec<_> = (0..4).map(|_| bot.take_turn(&STATE).action).collect();
        assert_eq!(
            actions,
            [Action::Wait, Action::Wait, Action::Wait, Action::Fire]
        );
        assert_eq!(bot.crash(), None);
    }
}
