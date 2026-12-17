#![forbid(unsafe_code)]
// Guest input must never cause a panic, so constructs that can panic are rejected.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]
//! A small RV32IM emulator core. Guest errors are reported as a [`Trap`], never as a panic.

mod cpu;
mod elf;
mod memory;
mod reg;
mod trap;
mod vm;

pub use cpu::{Cpu, StepEvent};
pub use elf::ElfError;
pub use memory::Memory;
pub use reg::Reg;
pub use trap::Trap;
pub use vm::{RunOutcome, Vm};
