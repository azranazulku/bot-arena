//! Runs a program compiled from C in the emulator; see `tests/c-smoke/smoke.c`.

use std::fs;

use rv_core::{Reg, RunOutcome, Vm};

const ELF: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/c-smoke/build/smoke.elf"
);

#[test]
fn compiled_c_program_runs() {
    let file = fs::read(ELF).unwrap_or_else(|error| {
        panic!("cannot read the C smoke test ({error}); run `make -C tests/c-smoke`")
    });
    let mut vm = Vm::from_elf(&file).unwrap();

    assert_eq!(vm.run(100_000), RunOutcome::Ecall);
    assert_eq!(vm.reg(Reg::A7), 93);
    assert_eq!(vm.reg(Reg::A0), 5050, "sum of 1..100");

    let bytes = vm.read_bytes(vm.reg(Reg::A1), vm.reg(Reg::A2)).unwrap();
    let (words, rest) = bytes.as_chunks::<4>();
    assert!(rest.is_empty());
    let sorted: Vec<i32> = words.iter().map(|word| i32::from_le_bytes(*word)).collect();
    assert_eq!(sorted, [-300, -7, 0, 5, 42, 1000]);
}
