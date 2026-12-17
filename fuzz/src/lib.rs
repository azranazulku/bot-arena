//! Helpers shared by the fuzz targets.

use rv_core::{Reg, RunOutcome, Vm};

/// Instruction budget per input: enough for loops, small enough to keep runs fast.
pub const FUEL: u64 = 10_000;

/// Largest buffer the simulated host handles in one call.
const MAX_BUFFER: u32 = 256;

const REGS: [Reg; 5] = [Reg::Ra, Reg::Sp, Reg::A0, Reg::A1, Reg::A7];

/// The observable result of a finished run.
#[derive(Debug, PartialEq)]
pub struct Summary {
    outcome: RunOutcome,
    executed: u64,
    regs: [u32; REGS.len()],
}

/// Runs `vm` for at most [`FUEL`] instructions, in runs of at most `slice` each.
///
/// Calls are answered like a real host would: a0 and a1 are treated as an untrusted
/// buffer, which is read and written back through the checked API.
pub fn drive(vm: &mut Vm, slice: u64) -> Summary {
    let mut executed = 0;
    let outcome = loop {
        let budget = slice.min(FUEL - executed);
        let outcome = vm.run(budget);
        assert!(vm.fuel_left() <= budget);
        executed += budget - vm.fuel_left();
        assert_eq!(vm.reg(Reg::Zero), 0);

        match outcome {
            RunOutcome::Trap(_) => break outcome,
            RunOutcome::Ecall => serve_call(vm),
            RunOutcome::OutOfFuel => assert_eq!(vm.fuel_left(), 0),
        }
        if executed == FUEL {
            break RunOutcome::OutOfFuel;
        }
    };
    Summary {
        outcome,
        executed,
        regs: REGS.map(|reg| vm.reg(reg)),
    }
}

fn serve_call(vm: &mut Vm) {
    let addr = vm.reg(Reg::A0);
    let len = vm.reg(Reg::A1).min(MAX_BUFFER);
    let result = match vm.read_bytes(addr, len).map(<[u8]>::to_vec) {
        Ok(mut buffer) => {
            buffer.reverse();
            assert_eq!(vm.write_bytes(addr, &buffer), Ok(()));
            assert_eq!(vm.read_bytes(addr, len), Ok(&buffer[..]));
            len
        }
        Err(_) => {
            assert!(vm.write_bytes(addr, &vec![0; len as usize]).is_err());
            u32::MAX
        }
    };
    vm.set_reg(Reg::A0, result);
}
