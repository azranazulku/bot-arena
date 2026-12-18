//! The calls a bot can make. `docs/DESIGN.md` lists them.

use crate::TurnState;

const CALL_YIELD: u32 = 1;
const CALL_GET_STATE: u32 = 2;
const CALL_RANDOM: u32 = 3;
const CALL_LOG: u32 = 4;
const CALL_FUEL_LEFT: u32 = 5;

/// What the tank does in a turn.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Do nothing.
    Wait = 0,
    /// Move one tile ahead.
    Forward = 1,
    /// Turn left by 90 degrees.
    TurnLeft = 2,
    /// Turn right by 90 degrees.
    TurnRight = 3,
    /// Shoot straight ahead.
    Fire = 4,
    /// See in every direction in the next turn.
    Scan = 5,
}

/// Ends the turn with an action. Returns at the start of the next turn.
pub fn yield_action(action: Action) {
    // SAFETY: This call does not access the bot's memory.
    unsafe { ecall(CALL_YIELD, action as u32, 0) };
}

/// Returns what the tank knows in this turn.
pub fn get_state() -> TurnState {
    let mut state = TurnState::EMPTY;
    let address = (&raw mut state).addr() as u32;
    // SAFETY: The engine writes at most the given number of bytes, all of them inside
    // `state`, which is not accessed in any other way until the call returns. Every field is
    // an integer, so any bytes are a valid `TurnState`.
    unsafe { ecall(CALL_GET_STATE, address, size_of::<TurnState>() as u32) };
    state
}

/// Returns a random number. The same match always produces the same numbers.
pub fn random() -> u32 {
    // SAFETY: This call does not access the bot's memory.
    unsafe { ecall(CALL_RANDOM, 0, 0) }
}

/// Returns how many instructions are left in this turn.
pub fn fuel_left() -> u32 {
    // SAFETY: This call does not access the bot's memory.
    unsafe { ecall(CALL_FUEL_LEFT, 0, 0) }
}

/// Logs `text`, which must not be longer than [`MAX_LOG`](crate::MAX_LOG). Returns how many
/// bytes were accepted.
pub(crate) fn log_bytes(text: &[u8]) -> usize {
    // SAFETY: The engine only reads the given bytes, and `text` is valid for reading.
    unsafe { ecall(CALL_LOG, text.as_ptr().addr() as u32, text.len() as u32) as usize }
}

/// Makes a call to the engine.
///
/// # Safety
///
/// If the call takes an address and a length, that memory must be valid for what the engine
/// does with it: for writing in `get_state`, for reading in `log`.
#[cfg(target_arch = "riscv32")]
unsafe fn ecall(number: u32, arg0: u32, arg1: u32) -> u32 {
    let result;
    // SAFETY: The engine only changes `a0`, and the memory that the caller vouches for. The
    // compiler has to assume that any memory may be accessed, because `nomem` is not set.
    unsafe {
        core::arch::asm!(
            "ecall",
            in("a7") number,
            inlateout("a0") arg0 => result,
            in("a1") arg1,
            options(nostack),
        );
    }
    result
}

/// Lets the crate compile on other targets, so that its tests can run there.
#[cfg(not(target_arch = "riscv32"))]
unsafe fn ecall(_number: u32, _arg0: u32, _arg1: u32) -> u32 {
    unimplemented!("bots only run inside the Bot Arena engine")
}
