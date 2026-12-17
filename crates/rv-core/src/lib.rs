#![forbid(unsafe_code)]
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
