use crate::{Cpu, ElfError, Memory, StepEvent, Trap, elf};

/// Why [`Vm::run`] returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    /// The program executed ECALL. Handle the call, then continue with
    /// `run(vm.fuel_left())`.
    Ecall,
    /// The instruction budget is used up. The next `run` resumes where this one stopped.
    OutOfFuel,
    /// The program crashed. `pc` stays on the faulting instruction.
    Trap(Trap),
}

/// A guest program together with its CPU, memory and instruction budget.
pub struct Vm {
    cpu: Cpu,
    mem: Memory,
    fuel: u64,
}

impl Vm {
    /// Creates a VM with no fuel.
    pub fn new(cpu: Cpu, mem: Memory) -> Self {
        Self { cpu, mem, fuel: 0 }
    }

    /// Loads an ELF executable into a new VM.
    ///
    /// `pc` is set to the entry point and `sp` to [`Memory::STACK_TOP`]. Anything the
    /// loader does not fully recognise is rejected; see [`ElfError`].
    pub fn from_elf(file: &[u8]) -> Result<Self, ElfError> {
        let (cpu, mem) = elf::load(file)?;
        Ok(Self::new(cpu, mem))
    }

    /// Runs until the program makes a call, traps, or has executed `fuel` instructions.
    ///
    /// `fuel` replaces any budget left over from the previous run. Every completed
    /// instruction costs 1, including ECALL; an instruction that traps costs nothing.
    pub fn run(&mut self, fuel: u64) -> RunOutcome {
        self.fuel = fuel;
        while self.fuel > 0 {
            let event = match self.cpu.step(&mut self.mem) {
                Ok(event) => event,
                Err(trap) => return RunOutcome::Trap(trap),
            };
            self.fuel -= 1;
            if event == StepEvent::Ecall {
                return RunOutcome::Ecall;
            }
        }
        RunOutcome::OutOfFuel
    }

    /// Instructions left in the current budget.
    pub fn fuel_left(&self) -> u64 {
        self.fuel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: u32 = Memory::PROGRAM_BASE;
    const DATA: u32 = 0x0002_0000;

    const ECALL: u32 = 0x0000_0073;
    const EBREAK: u32 = 0x0010_0073;

    /// Counts in x1 forever.
    const COUNT_FOREVER: [u32; 2] = [
        0x0010_8093, // loop: addi x1, x1, 1
        0xFFDF_F06F, //       jal  x0, loop
    ];

    /// Stores 1 + 2 + ... + 10 at DATA, then makes a call. Executes 36 instructions.
    const SUM: [u32; 8] = [
        0x0000_0093, //       addi x1, x0, 0
        0x0010_0113, //       addi x2, x0, 1
        0x00A0_0193, //       addi x3, x0, 10
        0x0020_80B3, // loop: add  x1, x1, x2
        0x0011_0113, //       addi x2, x2, 1
        0xFE21_DCE3, //       bge  x3, x2, loop
        0x0002_0237, //       lui  x4, 0x20
        0x0012_2023, //       sw   x1, 0(x4)
    ];
    const SUM_STEPS: u64 = 3 + 10 * 3 + 2 + 1;

    fn load(program: &[u32]) -> (Cpu, Memory) {
        let mut mem = Memory::new();
        let mut addr = BASE;
        for &inst in program {
            mem.write_u32(addr, inst).unwrap();
            addr += 4;
        }
        (Cpu::new(BASE), mem)
    }

    fn vm(program: &[u32]) -> Vm {
        let (cpu, mem) = load(program);
        Vm::new(cpu, mem)
    }

    fn sum_vm() -> Vm {
        let mut program = SUM.to_vec();
        program.push(ECALL);
        vm(&program)
    }

    #[test]
    fn infinite_loop_executes_exactly_the_budget() {
        // Odd and even budgets stop at different points of the loop.
        for budget in [1, 2, 1000, 1001] {
            let mut vm = vm(&COUNT_FOREVER);
            assert_eq!(vm.run(budget), RunOutcome::OutOfFuel);
            assert_eq!(vm.fuel_left(), 0);

            let (mut cpu, mut mem) = load(&COUNT_FOREVER);
            for _ in 0..budget {
                assert_eq!(cpu.step(&mut mem), Ok(StepEvent::Continue));
            }
            assert_eq!(vm.cpu, cpu, "budget {budget}");
        }
    }

    #[test]
    fn zero_fuel_executes_nothing() {
        let mut vm = vm(&[ECALL]);
        assert_eq!(vm.run(0), RunOutcome::OutOfFuel);
        assert_eq!(vm.cpu, Cpu::new(BASE));
    }

    #[test]
    fn resuming_after_out_of_fuel_matches_an_uninterrupted_run() {
        let mut uninterrupted = sum_vm();
        assert_eq!(uninterrupted.run(1_000_000), RunOutcome::Ecall);
        assert_eq!(uninterrupted.fuel_left(), 1_000_000 - SUM_STEPS);
        assert_eq!(uninterrupted.mem.read_u32(DATA), Ok(55));

        for slice in [1, 2, 7, 35] {
            let mut sliced = sum_vm();
            let mut runs = 1;
            while sliced.run(slice) == RunOutcome::OutOfFuel {
                runs += 1;
                assert!(runs <= SUM_STEPS, "program did not finish");
            }
            assert_eq!(runs, SUM_STEPS.div_ceil(slice));
            assert_eq!(sliced.cpu, uninterrupted.cpu, "slice {slice}");
            assert_eq!(sliced.mem.read_u32(DATA), Ok(55), "slice {slice}");
        }
    }

    #[test]
    fn ecall_stops_the_run_and_execution_resumes_after_it() {
        let mut vm = vm(&[ECALL, COUNT_FOREVER[0], ECALL]);
        assert_eq!(vm.run(10), RunOutcome::Ecall);
        assert_eq!(vm.cpu.pc, BASE + 4);
        assert_eq!(vm.fuel_left(), 9);

        assert_eq!(vm.run(vm.fuel_left()), RunOutcome::Ecall);
        assert_eq!(vm.cpu.pc, BASE + 12);
        assert_eq!(vm.fuel_left(), 7);
    }

    #[test]
    fn ecall_on_the_last_unit_of_fuel_is_still_reported() {
        let mut vm = vm(&[ECALL]);
        assert_eq!(vm.run(1), RunOutcome::Ecall);
        assert_eq!(vm.fuel_left(), 0);
    }

    #[test]
    fn each_run_replaces_the_budget() {
        let mut vm = vm(&[ECALL, COUNT_FOREVER[0], COUNT_FOREVER[1]]);
        assert_eq!(vm.run(100), RunOutcome::Ecall);
        assert_eq!(vm.run(5), RunOutcome::OutOfFuel);
        assert_eq!(vm.fuel_left(), 0);
    }

    #[test]
    fn trap_stops_the_run() {
        let mut vm = vm(&[COUNT_FOREVER[0], EBREAK]);
        for fuel_left in [9, 10] {
            assert_eq!(vm.run(10), RunOutcome::Trap(Trap::Breakpoint));
            assert_eq!(vm.cpu.pc, BASE + 4);
            assert_eq!(vm.fuel_left(), fuel_left);
        }
    }
}
