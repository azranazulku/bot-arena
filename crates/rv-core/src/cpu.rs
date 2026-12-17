use crate::{Memory, Trap};

/// Opcode shared by the register-immediate instructions (ADDI, SLTI, XORI, ...).
const OPCODE_OP_IMM: u32 = 0b001_0011;
/// Selects ADDI within `OPCODE_OP_IMM`.
const FUNCT3_ADDI: u32 = 0b000;

/// CPU state: 32 general-purpose registers and the program counter.
pub struct Cpu {
    regs: [u32; 32],
    pub pc: u32,
}

impl Cpu {
    /// Creates a CPU with all registers zeroed, starting at `pc`.
    pub fn new(pc: u32) -> Self {
        Self { regs: [0; 32], pc }
    }

    /// Fetches, decodes and executes a single instruction.
    ///
    /// On a trap, the registers and `pc` are left unchanged.
    pub fn step(&mut self, mem: &Memory) -> Result<(), Trap> {
        // Fetch
        let inst = mem.read_u32(self.pc)?;

        // Decode (I-type fields)
        let opcode = inst & 0x7F;
        let rd = ((inst >> 7) & 0x1F) as usize;
        let funct3 = (inst >> 12) & 0x7;
        let rs1 = ((inst >> 15) & 0x1F) as usize;
        // The shift on a signed value copies the sign bit into the upper bits.
        let imm = ((inst as i32) >> 20) as u32;

        // Execute
        match (opcode, funct3) {
            (OPCODE_OP_IMM, FUNCT3_ADDI) => {
                self.write_reg(rd, self.regs[rs1].wrapping_add(imm));
            }
            _ => return Err(Trap::IllegalInstruction),
        }

        self.pc = self.pc.wrapping_add(4);
        Ok(())
    }

    /// Writes a register. Writes to x0 are discarded, so it always reads as zero.
    fn write_reg(&mut self, rd: usize, value: u32) {
        if rd != 0 {
            self.regs[rd] = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: u32 = Memory::PROGRAM_BASE;

    /// Encodes `addi rd, rs1, imm`.
    fn addi(rd: u32, rs1: u32, imm: i32) -> u32 {
        ((imm as u32) << 20) | (rs1 << 15) | (rd << 7) | 0x13
    }

    /// Loads `program` at the program base and returns a CPU pointing at it.
    fn setup(program: &[u32]) -> (Cpu, Memory) {
        let mut mem = Memory::new();
        let mut addr = BASE;
        for &inst in program {
            mem.put_u32(addr, inst);
            addr += 4;
        }
        (Cpu::new(BASE), mem)
    }

    #[test]
    fn addi_adds_positive_immediate() {
        // Hand-checked encodings, so the test does not rely only on the helper:
        // addi x1, x0, 5 ; addi x2, x1, 7
        let (mut cpu, mem) = setup(&[0x0050_0093, 0x0070_8113]);
        assert_eq!(cpu.step(&mem), Ok(()));
        assert_eq!(cpu.step(&mem), Ok(()));
        assert_eq!(cpu.regs[1], 5);
        assert_eq!(cpu.regs[2], 12);
        assert_eq!(cpu.pc, BASE + 8);
    }

    #[test]
    fn addi_sign_extends_negative_immediate() {
        let (mut cpu, mem) = setup(&[addi(1, 0, -1), addi(2, 3, -2048)]);
        cpu.regs[3] = 3000;
        assert_eq!(cpu.step(&mem), Ok(()));
        assert_eq!(cpu.step(&mem), Ok(()));
        assert_eq!(cpu.regs[1], 0xFFFF_FFFF);
        assert_eq!(cpu.regs[2], 952);
    }

    #[test]
    fn x0_stays_zero() {
        let (mut cpu, mem) = setup(&[addi(0, 0, 5)]);
        assert_eq!(cpu.step(&mem), Ok(()));
        assert_eq!(cpu.regs[0], 0);
        assert_eq!(cpu.pc, BASE + 4);
    }

    #[test]
    fn addi_wraps_on_overflow() {
        let (mut cpu, mem) = setup(&[addi(1, 1, 1), addi(2, 2, 1)]);
        cpu.regs[1] = u32::MAX;
        cpu.regs[2] = i32::MAX as u32;
        assert_eq!(cpu.step(&mem), Ok(()));
        assert_eq!(cpu.step(&mem), Ok(()));
        assert_eq!(cpu.regs[1], 0);
        assert_eq!(cpu.regs[2], 0x8000_0000);
    }

    #[test]
    fn unknown_instruction_traps() {
        // All zeros, all ones, and SLTI x1, x0, 5 (same opcode as ADDI, funct3 = 2).
        for inst in [0x0000_0000, 0xFFFF_FFFF, 0x0050_2093] {
            let (mut cpu, mem) = setup(&[inst]);
            assert_eq!(cpu.step(&mem), Err(Trap::IllegalInstruction), "{inst:#x}");
            assert_eq!(cpu.pc, BASE, "pc must stay on the faulting instruction");
            assert_eq!(cpu.regs, [0; 32]);
        }
    }

    #[test]
    fn pc_outside_memory_traps() {
        let mem = Memory::new();
        for pc in [0, Memory::SIZE, 0xFFFF_FFFC] {
            let mut cpu = Cpu::new(pc);
            assert_eq!(cpu.step(&mem), Err(Trap::MemoryFault), "{pc:#x}");
            assert_eq!(cpu.pc, pc);
        }
    }
}
