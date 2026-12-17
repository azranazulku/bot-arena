use crate::{Memory, Trap};

/// Opcode shared by the register-immediate instructions (ADDI, SLTI, XORI, ...).
const OPCODE_OP_IMM: u32 = 0b001_0011;

// funct3 values that select the operation within `OPCODE_OP_IMM`.
const FUNCT3_ADDI: u32 = 0b000;
const FUNCT3_SLLI: u32 = 0b001;
const FUNCT3_SLTI: u32 = 0b010;
const FUNCT3_SLTIU: u32 = 0b011;
const FUNCT3_XORI: u32 = 0b100;
const FUNCT3_SRLI_SRAI: u32 = 0b101;
const FUNCT3_ORI: u32 = 0b110;
const FUNCT3_ANDI: u32 = 0b111;

// imm[11:5] values allowed in shift instructions.
const SHIFT_LOGICAL: u32 = 0b000_0000;
const SHIFT_ARITHMETIC: u32 = 0b010_0000;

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
        let result = match opcode {
            OPCODE_OP_IMM => op_imm(funct3, self.regs[rs1], imm)?,
            _ => return Err(Trap::IllegalInstruction),
        };

        self.write_reg(rd, result);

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

/// Computes the result of a register-immediate instruction.
///
/// `imm` is the sign-extended 12-bit immediate. Shifts use its low 5 bits as the
/// shift amount, and bits 11:5 must hold a defined value.
fn op_imm(funct3: u32, lhs: u32, imm: u32) -> Result<u32, Trap> {
    let shamt = imm & 0x1F;
    let shift_kind = (imm >> 5) & 0x7F;

    let result = match (funct3, shift_kind) {
        (FUNCT3_ADDI, _) => lhs.wrapping_add(imm),
        (FUNCT3_SLTI, _) => u32::from((lhs as i32) < (imm as i32)),
        (FUNCT3_SLTIU, _) => u32::from(lhs < imm),
        (FUNCT3_XORI, _) => lhs ^ imm,
        (FUNCT3_ORI, _) => lhs | imm,
        (FUNCT3_ANDI, _) => lhs & imm,
        (FUNCT3_SLLI, SHIFT_LOGICAL) => lhs << shamt,
        (FUNCT3_SRLI_SRAI, SHIFT_LOGICAL) => lhs >> shamt,
        // Shifting a signed value right copies the sign bit into the vacated bits.
        (FUNCT3_SRLI_SRAI, SHIFT_ARITHMETIC) => ((lhs as i32) >> shamt) as u32,
        _ => return Err(Trap::IllegalInstruction),
    };
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: u32 = Memory::PROGRAM_BASE;

    /// Encodes a register-immediate instruction.
    fn encode_op_imm(funct3: u32, rd: u32, rs1: u32, imm: i32) -> u32 {
        ((imm as u32) << 20) | (rs1 << 15) | (funct3 << 12) | (rd << 7) | 0x13
    }

    /// Encodes `addi rd, rs1, imm`.
    fn addi(rd: u32, rs1: u32, imm: i32) -> u32 {
        encode_op_imm(0, rd, rs1, imm)
    }

    /// Runs `inst`, which must have the form `op x2, x1, imm`, with x1 = `x1`; returns x2.
    fn run_one(inst: u32, x1: u32) -> u32 {
        let (mut cpu, mem) = setup(&[inst]);
        cpu.regs[1] = x1;
        assert_eq!(cpu.step(&mem), Ok(()), "{inst:#x}");
        assert_eq!(cpu.pc, BASE + 4);
        cpu.regs[2]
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
    fn op_imm_matches_known_encodings() {
        // Hand-checked encodings, so the tests do not rely only on the helper.
        assert_eq!(run_one(0x0050_A113, 4), 1); // slti  x2, x1, 5
        assert_eq!(run_one(0x0050_B113, 4), 1); // sltiu x2, x1, 5
        assert_eq!(run_one(0x0050_C113, 4), 1); // xori  x2, x1, 5
        assert_eq!(run_one(0x0050_E113, 2), 7); // ori   x2, x1, 5
        assert_eq!(run_one(0x0050_F113, 6), 4); // andi  x2, x1, 5
        assert_eq!(run_one(0x0050_9113, 1), 32); // slli  x2, x1, 5
        assert_eq!(run_one(0x0050_D113, 64), 2); // srli  x2, x1, 5
        assert_eq!(run_one(0x4050_D113, 64), 2); // srai  x2, x1, 5
    }

    #[test]
    fn slti_compares_signed() {
        let slti = |x1, imm| run_one(encode_op_imm(2, 2, 1, imm), x1);
        assert_eq!(slti(5, 5), 0);
        assert_eq!(slti(-1i32 as u32, 0), 1);
        assert_eq!(slti(0, -1), 0);
        assert_eq!(slti(i32::MIN as u32, -2048), 1);
    }

    #[test]
    fn sltiu_compares_unsigned() {
        let sltiu = |x1, imm| run_one(encode_op_imm(3, 2, 1, imm), x1);
        assert_eq!(sltiu(5, 5), 0);
        // 0xFFFFFFFF is the largest unsigned value, not -1.
        assert_eq!(sltiu(u32::MAX, 0), 0);
        // The immediate is sign-extended first, then compared as unsigned.
        assert_eq!(sltiu(0, -1), 1);
        assert_eq!(sltiu(u32::MAX, -1), 0);
    }

    #[test]
    fn xori_flips_bits() {
        assert_eq!(
            run_one(encode_op_imm(4, 2, 1, 0x0FF), 0x1234_5678),
            0x1234_5687
        );
        // xori with -1 is bitwise NOT.
        assert_eq!(
            run_one(encode_op_imm(4, 2, 1, -1), 0x1234_5678),
            0xEDCB_A987
        );
    }

    #[test]
    fn ori_sets_bits() {
        assert_eq!(
            run_one(encode_op_imm(6, 2, 1, 0x0FF), 0x1234_5600),
            0x1234_56FF
        );
        assert_eq!(run_one(encode_op_imm(6, 2, 1, -2048), 1), 0xFFFF_F801);
    }

    #[test]
    fn andi_masks_bits() {
        assert_eq!(run_one(encode_op_imm(7, 2, 1, 0x0FF), 0x1234_5678), 0x78);
        assert_eq!(
            run_one(encode_op_imm(7, 2, 1, -16), 0x1234_5678),
            0x1234_5670
        );
    }

    #[test]
    fn slli_shifts_left() {
        assert_eq!(run_one(encode_op_imm(1, 2, 1, 4), 0xF000_0001), 0x10);
        assert_eq!(run_one(encode_op_imm(1, 2, 1, 0), 0xF000_0001), 0xF000_0001);
        assert_eq!(run_one(encode_op_imm(1, 2, 1, 31), 1), 0x8000_0000);
    }

    #[test]
    fn srli_fills_with_zeros() {
        assert_eq!(run_one(encode_op_imm(5, 2, 1, 4), 0x8000_0000), 0x0800_0000);
        assert_eq!(run_one(encode_op_imm(5, 2, 1, 31), 0x8000_0000), 1);
    }

    #[test]
    fn srai_preserves_sign_bit() {
        let srai = |x1, shamt| run_one(encode_op_imm(5, 2, 1, 0x400 | shamt), x1);
        assert_eq!(srai(0x8000_0000, 4), 0xF800_0000);
        assert_eq!(srai(0x8000_0000, 31), 0xFFFF_FFFF);
        assert_eq!(srai(0x4000_0000, 4), 0x0400_0000);
    }

    #[test]
    fn shifts_with_invalid_upper_immediate_trap() {
        const SLLI: u32 = 1;
        const SRLI_SRAI: u32 = 5;
        for upper in 0..128 {
            for funct3 in [SLLI, SRLI_SRAI] {
                // 0x00 is valid for both; 0x20 selects SRAI and is valid only there.
                if upper == 0x00 || (upper == 0x20 && funct3 == SRLI_SRAI) {
                    continue;
                }
                let (mut cpu, mem) = setup(&[encode_op_imm(funct3, 2, 1, (upper << 5) | 3)]);
                assert_eq!(
                    cpu.step(&mem),
                    Err(Trap::IllegalInstruction),
                    "funct3={funct3} imm[11:5]={upper:#x}"
                );
                assert_eq!(cpu.pc, BASE);
                assert_eq!(cpu.regs, [0; 32]);
            }
        }
    }

    #[test]
    fn unknown_instruction_traps() {
        // All zeros, all ones, and fadd.s f1, f0, f0 (floating point is never supported).
        for inst in [0x0000_0000, 0xFFFF_FFFF, 0x0000_00D3] {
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
