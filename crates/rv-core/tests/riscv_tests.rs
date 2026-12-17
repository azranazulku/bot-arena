//! Runs the official riscv-tests suite (rv32ui and rv32um) in the emulator.
//!
//! The tests are built by `tests/riscv/Makefile`. Each one ends with an ECALL that reports
//! the result; see `tests/riscv/env/riscv_test.h`.

use std::fs;
use std::path::Path;

use rv_core::{Reg, RunOutcome, Vm};

const BUILD_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/riscv/build");

/// Number of tests the Makefile builds. Guards against passing with an incomplete build;
/// update it when a new riscv-tests version adds or removes tests.
const EXPECTED_TESTS: usize = 49;

/// Far more than any test needs, so running out means the test is stuck.
const FUEL: u64 = 1_000_000;

const EXIT: u32 = 93;

/// Runs one test and describes what went wrong, if anything.
fn run(path: &Path) -> Result<(), String> {
    let file = fs::read(path).map_err(|error| format!("cannot read file: {error}"))?;
    let mut vm = Vm::from_elf(&file).map_err(|error| format!("rejected by loader: {error:?}"))?;

    let outcome = vm.run(FUEL);
    // The tests keep the number of the running case in gp.
    let case = vm.reg(Reg::Gp);
    match outcome {
        RunOutcome::Ecall if vm.reg(Reg::A7) != EXIT => Err(format!(
            "unexpected call {} in case {case}",
            vm.reg(Reg::A7)
        )),
        RunOutcome::Ecall => match vm.reg(Reg::A0) {
            0 => Ok(()),
            failed => Err(format!("case {failed} failed")),
        },
        RunOutcome::OutOfFuel => Err(format!("did not finish, stuck in case {case}")),
        RunOutcome::Trap(trap) => Err(format!("trapped with {trap:?} in case {case}")),
    }
}

#[test]
fn official_riscv_tests_pass() {
    let mut paths: Vec<_> = fs::read_dir(BUILD_DIR)
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "elf"))
        .collect();
    paths.sort();
    assert_eq!(
        paths.len(),
        EXPECTED_TESTS,
        "riscv-tests are missing or incomplete; run `make -C tests/riscv`"
    );

    let failures: Vec<_> = paths
        .iter()
        .filter_map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy();
            run(path).err().map(|reason| format!("  {name}: {reason}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {EXPECTED_TESTS} riscv-tests failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
    println!("{EXPECTED_TESTS} riscv-tests passed");
}
