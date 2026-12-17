use crate::{Cpu, ElfError, Memory, Reg, StepEvent, Trap, elf};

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

    /// Reads a register.
    pub fn reg(&self, reg: Reg) -> u32 {
        self.cpu.reg(reg)
    }

    /// Writes a register. Writes to [`Reg::Zero`] are discarded.
    pub fn set_reg(&mut self, reg: Reg, value: u32) {
        self.cpu.set_reg(reg, value);
    }

    /// Borrows a buffer from guest memory.
    ///
    /// `addr` and `len` may come straight from the program: a buffer that is not entirely
    /// inside accessible memory is a [`Trap::MemoryFault`]. Callers should still limit
    /// `len` where a call defines a maximum.
    pub fn read_bytes(&self, addr: u32, len: u32) -> Result<&[u8], Trap> {
        self.mem.read_bytes(addr, len)
    }

    /// Copies `data` into guest memory, with the same checks as [`Vm::read_bytes`].
    ///
    /// On a trap, nothing is written.
    pub fn write_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), Trap> {
        self.mem.write_bytes(addr, data)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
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
    fn registers_are_named_by_the_abi() {
        // addi xN, x0, N for every register
        let program: Vec<u32> = (0..32).map(|n| (n << 20) | (n << 7) | 0x13).collect();
        let mut vm = vm(&program);
        assert_eq!(vm.run(32), RunOutcome::OutOfFuel);

        for (reg, number) in [
            (Reg::Zero, 0),
            (Reg::Ra, 1),
            (Reg::Sp, 2),
            (Reg::Gp, 3),
            (Reg::Tp, 4),
            (Reg::T0, 5),
            (Reg::T2, 7),
            (Reg::S0, 8),
            (Reg::S1, 9),
            (Reg::A0, 10),
            (Reg::A7, 17),
            (Reg::S2, 18),
            (Reg::S11, 27),
            (Reg::T3, 28),
            (Reg::T6, 31),
        ] {
            assert_eq!(vm.reg(reg), number, "{reg:?}");
        }
    }

    #[test]
    fn set_reg_writes_registers_except_zero() {
        let mut vm = vm(&[ECALL]);
        vm.set_reg(Reg::A0, 7);
        vm.set_reg(Reg::Zero, 7);
        assert_eq!(vm.reg(Reg::A0), 7);
        assert_eq!(vm.reg(Reg::Zero), 0);
    }

    #[test]
    fn host_can_serve_a_call_through_the_public_api() {
        // Passes a 3-byte buffer to call 9, then adds 1 to the result.
        let mut vm = vm(&[
            0x0002_0537, // lui  a0, 0x20
            0x0030_0593, // addi a1, x0, 3
            0x0090_0893, // addi a7, x0, 9
            ECALL,
            0x0015_0513, // addi a0, a0, 1
            ECALL,
        ]);
        vm.write_bytes(DATA, b"abc").unwrap();

        assert_eq!(vm.run(100), RunOutcome::Ecall);
        assert_eq!(vm.reg(Reg::A7), 9);
        let (addr, len) = (vm.reg(Reg::A0), vm.reg(Reg::A1));
        assert_eq!(vm.read_bytes(addr, len), Ok(&b"abc"[..]));
        vm.write_bytes(addr, b"xyz").unwrap();
        vm.set_reg(Reg::A0, 41);

        assert_eq!(vm.run(vm.fuel_left()), RunOutcome::Ecall);
        assert_eq!(vm.reg(Reg::A0), 42);
        assert_eq!(vm.read_bytes(DATA, 3), Ok(&b"xyz"[..]));
    }

    #[test]
    fn buffers_outside_memory_fault() {
        let mut vm = vm(&[ECALL]);
        for addr in [0, Memory::STACK_TOP - 3, u32::MAX] {
            assert_eq!(vm.read_bytes(addr, 4), Err(Trap::MemoryFault));
            assert_eq!(vm.write_bytes(addr, &[1; 4]), Err(Trap::MemoryFault));
        }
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
