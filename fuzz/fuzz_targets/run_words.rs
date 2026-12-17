//! Executes arbitrary instruction words.
//!
//! Also checks that pausing and resuming does not change the result.
#![no_main]

use bot_arena_fuzz::{FUEL, drive};
use libfuzzer_sys::fuzz_target;
use rv_core::{Cpu, Memory, Vm};

fn load(program: &[u8]) -> Vm {
    let mut mem = Memory::new();
    mem.write_bytes(Memory::PROGRAM_BASE, program)
        .expect("fuzz inputs are smaller than guest memory");
    Vm::new(Cpu::new(Memory::PROGRAM_BASE), mem)
}

fuzz_target!(|input: &[u8]| {
    let Some((&slice, program)) = input.split_first() else {
        return;
    };
    let (words, _) = program.as_chunks::<4>();
    let program = words.as_flattened();

    let uninterrupted = drive(&mut load(program), FUEL);
    let sliced = drive(&mut load(program), u64::from(slice) + 1);
    assert_eq!(uninterrupted, sliced);
});
