#![forbid(unsafe_code)]
//! A small RV32IM emulator core. Guest errors are reported as a [`Trap`], never as a panic.

mod cpu;
mod memory;
mod trap;

pub use cpu::{Cpu, StepEvent};
pub use memory::Memory;
pub use trap::Trap;
