use crate::{Memory, Trap};

/// Register-immediate instructions (ADDI, SLTI, XORI, ...).
const OPCODE_OP_IMM: u32 = 0b001_0011;
/// Register-register instructions (ADD, SUB, SLT, ...).
const OPCODE_OP: u32 = 0b011_0011;
const OPCODE_LUI: u32 = 0b011_0111;
const OPCODE_AUIPC: u32 = 0b001_0111;
const OPCODE_JAL: u32 = 0b110_1111;
const OPCODE_JALR: u32 = 0b110_0111;
/// Conditional branches (BEQ, BNE, BLT, ...).
const OPCODE_BRANCH: u32 = 0b110_0011;

// funct3 values that select the ALU operation, shared by both opcodes.
const FUNCT3_ADD_SUB: u32 = 0b000;
const FUNCT3_SLL: u32 = 0b001;
const FUNCT3_SLT: u32 = 0b010;
const FUNCT3_SLTU: u32 = 0b011;
const FUNCT3_XOR: u32 = 0b100;
const FUNCT3_SRL_SRA: u32 = 0b101;
const FUNCT3_OR: u32 = 0b110;
const FUNCT3_AND: u32 = 0b111;

// funct3 values of the jump and branch instructions.
const FUNCT3_JALR: u32 = 0b000;
const FUNCT3_BEQ: u32 = 0b000;
const FUNCT3_BNE: u32 = 0b001;
const FUNCT3_BLT: u32 = 0b100;
const FUNCT3_BGE: u32 = 0b101;
const FUNCT3_BLTU: u32 = 0b110;
const FUNCT3_BGEU: u32 = 0b111;

/// funct7 of the default operations.
const FUNCT7_BASE: u32 = 0b000_0000;
/// funct7 of the alternate operations: SUB instead of ADD, SRA instead of SRL.
const FUNCT7_ALT: u32 = 0b010_0000;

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

        // Decode
        let opcode = inst & 0x7F;
        let rd = ((inst >> 7) & 0x1F) as usize;
        let funct3 = (inst >> 12) & 0x7;
        let funct7 = inst >> 25;
        let rs1 = self.regs[((inst >> 15) & 0x1F) as usize];
        let rs2 = self.regs[((inst >> 20) & 0x1F) as usize];

        // Execute: compute the next pc and the value for rd, if the instruction has one.
        let return_addr = self.pc.wrapping_add(4);
        let mut next_pc = return_addr;
        let result = match opcode {
            OPCODE_OP => Some(alu(funct3, funct7, rs1, rs2)?),
            OPCODE_OP_IMM => {
                // Only shifts have a funct7 field; elsewhere those bits belong to imm.
                let funct7 = match funct3 {
                    FUNCT3_SLL | FUNCT3_SRL_SRA => funct7,
                    _ => FUNCT7_BASE,
                };
                Some(alu(funct3, funct7, rs1, imm_i(inst))?)
            }
            OPCODE_LUI => Some(imm_u(inst)),
            OPCODE_AUIPC => Some(self.pc.wrapping_add(imm_u(inst))),
            OPCODE_JAL => {
                next_pc = self.pc.wrapping_add(imm_j(inst));
                Some(return_addr)
            }
            OPCODE_JALR if funct3 == FUNCT3_JALR => {
                // The spec requires clearing the lowest bit of the target.
                next_pc = rs1.wrapping_add(imm_i(inst)) & !1;
                Some(return_addr)
            }
            OPCODE_BRANCH => {
                if branch_taken(funct3, rs1, rs2)? {
                    next_pc = self.pc.wrapping_add(imm_b(inst));
                }
                None
            }
            _ => return Err(Trap::IllegalInstruction),
        };

        // Without the C extension, every instruction address is a multiple of 4.
        if !next_pc.is_multiple_of(4) {
            return Err(Trap::MisalignedFetch);
        }

        // Nothing can trap from here on, so state changes are all-or-nothing.
        if let Some(value) = result {
            self.write_reg(rd, value);
        }
        self.pc = next_pc;
        Ok(())
    }

    /// Writes a register. Writes to x0 are discarded, so it always reads as zero.
    fn write_reg(&mut self, rd: usize, value: u32) {
        if rd != 0 {
            self.regs[rd] = value;
        }
    }
}

// Immediate decoders. The sign bit is always bit 31 of the instruction; shifting a
// signed value right copies it into the upper bits.

/// I-type: imm[11:0] in bits 31:20.
fn imm_i(inst: u32) -> u32 {
    ((inst as i32) >> 20) as u32
}

/// U-type: imm[31:12] in bits 31:12; the low 12 bits are zero.
fn imm_u(inst: u32) -> u32 {
    inst & 0xFFFF_F000
}

/// B-type: imm[12|10:5] in bits 31:25, imm[4:1|11] in bits 11:7.
fn imm_b(inst: u32) -> u32 {
    let sign = ((inst as i32) >> 31) as u32;
    (sign << 12) | ((inst >> 7) & 0x1) << 11 | ((inst >> 25) & 0x3F) << 5 | ((inst >> 8) & 0xF) << 1
}

/// J-type: imm[20|10:1|11|19:12] in bits 31:12.
fn imm_j(inst: u32) -> u32 {
    let sign = ((inst as i32) >> 31) as u32;
    (sign << 20) | (inst & 0x000F_F000) | ((inst >> 20) & 0x1) << 11 | ((inst >> 21) & 0x3FF) << 1
}

/// Evaluates a branch condition. Undefined `funct3` values are illegal instructions.
fn branch_taken(funct3: u32, lhs: u32, rhs: u32) -> Result<bool, Trap> {
    let taken = match funct3 {
        FUNCT3_BEQ => lhs == rhs,
        FUNCT3_BNE => lhs != rhs,
        FUNCT3_BLT => (lhs as i32) < (rhs as i32),
        FUNCT3_BGE => (lhs as i32) >= (rhs as i32),
        FUNCT3_BLTU => lhs < rhs,
        FUNCT3_BGEU => lhs >= rhs,
        _ => return Err(Trap::IllegalInstruction),
    };
    Ok(taken)
}

/// Computes an ALU operation; `rhs` is either rs2 or the sign-extended immediate.
///
/// Undefined `funct3`/`funct7` combinations are illegal instructions.
fn alu(funct3: u32, funct7: u32, lhs: u32, rhs: u32) -> Result<u32, Trap> {
    // Shifts use only the low 5 bits of the right operand.
    let shamt = rhs & 0x1F;

    let result = match (funct3, funct7) {
        (FUNCT3_ADD_SUB, FUNCT7_BASE) => lhs.wrapping_add(rhs),
        (FUNCT3_ADD_SUB, FUNCT7_ALT) => lhs.wrapping_sub(rhs),
        (FUNCT3_SLL, FUNCT7_BASE) => lhs << shamt,
        (FUNCT3_SLT, FUNCT7_BASE) => u32::from((lhs as i32) < (rhs as i32)),
        (FUNCT3_SLTU, FUNCT7_BASE) => u32::from(lhs < rhs),
        (FUNCT3_XOR, FUNCT7_BASE) => lhs ^ rhs,
        (FUNCT3_SRL_SRA, FUNCT7_BASE) => lhs >> shamt,
        // Shifting a signed value right copies the sign bit into the vacated bits.
        (FUNCT3_SRL_SRA, FUNCT7_ALT) => ((lhs as i32) >> shamt) as u32,
        (FUNCT3_OR, FUNCT7_BASE) => lhs | rhs,
        (FUNCT3_AND, FUNCT7_BASE) => lhs & rhs,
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

    /// Encodes the register-register instruction `op x3, x1, x2`.
    fn encode_op(funct7: u32, funct3: u32) -> u32 {
        (funct7 << 25) | (2 << 20) | (1 << 15) | (funct3 << 12) | (3 << 7) | 0x33
    }

    /// Runs `op x3, x1, x2` with the given operands; returns x3.
    fn run_op(inst: u32, x1: u32, x2: u32) -> u32 {
        let (mut cpu, mem) = setup(&[inst]);
        cpu.regs[1] = x1;
        cpu.regs[2] = x2;
        assert_eq!(cpu.step(&mem), Ok(()), "{inst:#x}");
        assert_eq!(cpu.pc, BASE + 4);
        cpu.regs[3]
    }

    // Hand-checked encodings of `op x3, x1, x2`.
    const ADD: u32 = 0x0020_81B3;
    const SUB: u32 = 0x4020_81B3;
    const SLL: u32 = 0x0020_91B3;
    const SLT: u32 = 0x0020_A1B3;
    const SLTU: u32 = 0x0020_B1B3;
    const XOR: u32 = 0x0020_C1B3;
    const SRL: u32 = 0x0020_D1B3;
    const SRA: u32 = 0x4020_D1B3;
    const OR: u32 = 0x0020_E1B3;
    const AND: u32 = 0x0020_F1B3;

    #[test]
    fn add_adds_and_wraps() {
        assert_eq!(run_op(ADD, 5, 7), 12);
        assert_eq!(run_op(ADD, u32::MAX, 2), 1);
    }

    #[test]
    fn sub_subtracts_rs2_from_rs1() {
        assert_eq!(run_op(SUB, 7, 5), 2);
    }

    #[test]
    fn sub_wraps_on_overflow() {
        assert_eq!(run_op(SUB, 0, 1), u32::MAX);
        assert_eq!(run_op(SUB, 0x8000_0000, 1), 0x7FFF_FFFF);
    }

    #[test]
    fn xor_or_and_combine_bits() {
        assert_eq!(run_op(XOR, 0b1100, 0b1010), 0b0110);
        assert_eq!(run_op(OR, 0b1100, 0b1010), 0b1110);
        assert_eq!(run_op(AND, 0b1100, 0b1010), 0b1000);
    }

    #[test]
    fn sll_srl_sra_shift_by_rs2() {
        assert_eq!(run_op(SLL, 0xF000_0001, 4), 0x10);
        assert_eq!(run_op(SRL, 0x8000_0000, 4), 0x0800_0000);
        assert_eq!(run_op(SRA, 0x8000_0000, 4), 0xF800_0000);
    }

    #[test]
    fn register_shifts_use_only_low_five_bits_of_rs2() {
        for inst in [SLL, SRL, SRA] {
            let x1 = 0x8000_0001;
            assert_eq!(run_op(inst, x1, 32), x1, "{inst:#x}");
            assert_eq!(
                run_op(inst, x1, 0xFFFF_FFE4),
                run_op(inst, x1, 4),
                "{inst:#x}"
            );
        }
    }

    #[test]
    fn slt_and_sltu_compare_rs1_with_rs2() {
        for inst in [SLT, SLTU] {
            assert_eq!(run_op(inst, 4, 5), 1, "{inst:#x}");
            assert_eq!(run_op(inst, 5, 5), 0, "{inst:#x}");
            assert_eq!(run_op(inst, 5, 4), 0, "{inst:#x}");
        }
    }

    #[test]
    fn slt_and_sltu_differ_on_negative_numbers() {
        let minus_one = -1i32 as u32;
        assert_eq!(run_op(SLT, minus_one, 1), 1);
        assert_eq!(run_op(SLTU, minus_one, 1), 0);
        assert_eq!(run_op(SLT, 1, minus_one), 0);
        assert_eq!(run_op(SLTU, 1, minus_one), 1);
    }

    #[test]
    fn register_ops_with_invalid_funct7_trap() {
        for funct7 in 0..128 {
            for funct3 in 0..8 {
                let valid = match funct7 {
                    0x00 => true,
                    0x20 => funct3 == 0 || funct3 == 5, // SUB, SRA
                    0x01 => continue, // reserved for the M extension (MUL, DIV, ...)
                    _ => false,
                };
                if valid {
                    continue;
                }
                let (mut cpu, mem) = setup(&[encode_op(funct7, funct3)]);
                assert_eq!(
                    cpu.step(&mem),
                    Err(Trap::IllegalInstruction),
                    "funct7={funct7:#x} funct3={funct3}"
                );
                assert_eq!(cpu.pc, BASE);
                assert_eq!(cpu.regs, [0; 32]);
            }
        }
    }

    // funct3 values of the branch instructions.
    const BEQ: u32 = 0;
    const BNE: u32 = 1;
    const BLT: u32 = 4;
    const BGE: u32 = 5;
    const BLTU: u32 = 6;
    const BGEU: u32 = 7;

    /// Encodes `jal rd, offset`.
    fn jal(rd: u32, offset: i32) -> u32 {
        let o = offset as u32;
        let imm = ((o >> 20) & 1) << 31
            | ((o >> 1) & 0x3FF) << 21
            | ((o >> 11) & 1) << 20
            | ((o >> 12) & 0xFF) << 12;
        imm | (rd << 7) | 0x6F
    }

    /// Encodes `jalr rd, offset(rs1)`.
    fn jalr(rd: u32, rs1: u32, offset: i32) -> u32 {
        ((offset as u32) << 20) | (rs1 << 15) | (rd << 7) | 0x67
    }

    /// Encodes a branch comparing `rs1` with `rs2`.
    fn branch(funct3: u32, rs1: u32, rs2: u32, offset: i32) -> u32 {
        let o = offset as u32;
        let imm = ((o >> 12) & 1) << 31
            | ((o >> 5) & 0x3F) << 25
            | ((o >> 1) & 0xF) << 8
            | ((o >> 11) & 1) << 7;
        imm | (rs2 << 20) | (rs1 << 15) | (funct3 << 12) | 0x63
    }

    /// Runs `inst` with the given x1 and x2, expecting no trap.
    fn run_with(inst: u32, x1: u32, x2: u32) -> Cpu {
        let (mut cpu, mem) = setup(&[inst]);
        cpu.regs[1] = x1;
        cpu.regs[2] = x2;
        assert_eq!(cpu.step(&mem), Ok(()), "{inst:#x}");
        cpu
    }

    /// Reports whether a branch is taken for the given operands.
    fn taken(funct3: u32, x1: u32, x2: u32) -> bool {
        match run_with(branch(funct3, 1, 2, 16), x1, x2).pc - BASE {
            16 => true,
            4 => false,
            other => panic!("unexpected pc offset {other}"),
        }
    }

    #[test]
    fn jump_helpers_match_known_encodings() {
        // Hand-checked encodings, so the tests do not rely only on the helpers.
        assert_eq!(jal(1, 8), 0x0080_00EF);
        assert_eq!(jal(0, -4), 0xFFDF_F06F);
        assert_eq!(jalr(0, 1, 0), 0x0000_8067);
        assert_eq!(branch(BEQ, 1, 2, 8), 0x0020_8463);
        assert_eq!(branch(BNE, 1, 0, -4), 0xFE00_9EE3);
    }

    #[test]
    fn lui_loads_upper_immediate() {
        // lui x1, 0x12345 ; lui x1, 0xFFFFF
        assert_eq!(run_with(0x1234_50B7, 0xFFFF_FFFF, 0).regs[1], 0x1234_5000);
        let cpu = run_with(0xFFFF_F0B7, 0, 0);
        assert_eq!(cpu.regs[1], 0xFFFF_F000);
        assert_eq!(cpu.pc, BASE + 4);
    }

    #[test]
    fn auipc_adds_upper_immediate_to_pc() {
        // auipc x1, 0x12345 ; auipc x1, 0xFFFFF (adds -4096)
        assert_eq!(run_with(0x1234_5097, 0, 0).regs[1], BASE + 0x1234_5000);
        let cpu = run_with(0xFFFF_F097, 0, 0);
        assert_eq!(cpu.regs[1], BASE - 0x1000);
        assert_eq!(cpu.pc, BASE + 4);
    }

    #[test]
    fn jal_jumps_and_links() {
        // Each power of two exercises a single immediate bit.
        for offset in (2..20).map(|bit| 1 << bit).chain([-4, -2048, -(1 << 20)]) {
            let cpu = run_with(jal(1, offset), 0, 0);
            assert_eq!(cpu.pc, BASE.wrapping_add_signed(offset), "{offset}");
            assert_eq!(cpu.regs[1], BASE + 4);
        }
    }

    #[test]
    fn jumps_with_rd_x0_do_not_link() {
        assert_eq!(run_with(jal(0, 8), 0, 0).regs, [0; 32]);
        assert_eq!(run_with(jalr(0, 0, 8), 0, 0).regs, [0; 32]);
    }

    #[test]
    fn jalr_jumps_to_register_plus_offset_and_links() {
        for offset in [0, 4, 2044, -4, -2048] {
            let cpu = run_with(jalr(3, 1, offset), 0x2_0000, 0);
            assert_eq!(cpu.pc, 0x2_0000u32.wrapping_add_signed(offset), "{offset}");
            assert_eq!(cpu.regs[3], BASE + 4);
        }
    }

    #[test]
    fn jalr_reads_rs1_before_writing_rd() {
        let cpu = run_with(jalr(1, 1, 8), 0x2_0000, 0);
        assert_eq!(cpu.pc, 0x2_0008);
        assert_eq!(cpu.regs[1], BASE + 4);
    }

    #[test]
    fn jalr_clears_lowest_target_bit() {
        assert_eq!(run_with(jalr(3, 1, 0), 0x2_0001, 0).pc, 0x2_0000);
        assert_eq!(run_with(jalr(3, 1, 1), 0x2_0000, 0).pc, 0x2_0000);
        // The bit is cleared in the sum, not in rs1: 0x20003 + 1 = 0x20004.
        assert_eq!(run_with(jalr(3, 1, 1), 0x2_0003, 0).pc, 0x2_0004);
    }

    #[test]
    fn jalr_with_nonzero_funct3_traps() {
        let (mut cpu, mem) = setup(&[jalr(1, 0, 8) | (1 << 12)]);
        assert_eq!(cpu.step(&mem), Err(Trap::IllegalInstruction));
    }

    #[test]
    fn branch_offsets_are_decoded_and_sign_extended() {
        // Each power of two exercises a single immediate bit.
        for offset in (2..12).map(|bit| 1 << bit).chain([-4, -2048, -4096]) {
            let cpu = run_with(branch(BEQ, 1, 2, offset), 0, 0);
            assert_eq!(cpu.pc, BASE.wrapping_add_signed(offset), "{offset}");
            assert_eq!(cpu.regs, [0; 32], "branches must not write registers");
        }
    }

    #[test]
    fn beq_and_bne_test_equality() {
        assert!(taken(BEQ, 5, 5));
        assert!(!taken(BEQ, 5, 6));
        assert!(taken(BNE, 5, 6));
        assert!(!taken(BNE, 5, 5));
    }

    #[test]
    fn ordered_branches_compare_rs1_with_rs2() {
        for less_than in [BLT, BLTU] {
            assert!(taken(less_than, 4, 5));
            assert!(!taken(less_than, 5, 5));
            assert!(!taken(less_than, 5, 4));
        }
        for greater_or_equal in [BGE, BGEU] {
            assert!(!taken(greater_or_equal, 4, 5));
            assert!(taken(greater_or_equal, 5, 5));
            assert!(taken(greater_or_equal, 5, 4));
        }
    }

    #[test]
    fn signed_and_unsigned_branches_differ_on_negative_numbers() {
        let minus_one = -1i32 as u32;
        assert!(taken(BLT, minus_one, 1));
        assert!(!taken(BLTU, minus_one, 1));
        assert!(!taken(BGE, minus_one, 1));
        assert!(taken(BGEU, minus_one, 1));
    }

    #[test]
    fn undefined_branch_funct3_traps() {
        for funct3 in [2, 3] {
            let (mut cpu, mem) = setup(&[branch(funct3, 1, 2, 8)]);
            assert_eq!(cpu.step(&mem), Err(Trap::IllegalInstruction));
        }
    }

    #[test]
    fn misaligned_target_traps_without_side_effects() {
        for inst in [
            jal(1, 2),
            jal(1, -2),
            jalr(1, 0, 2),
            jalr(1, 0, 3), // still misaligned after the lowest bit is cleared
            branch(BEQ, 1, 2, 2),
        ] {
            let (mut cpu, mem) = setup(&[inst]);
            assert_eq!(cpu.step(&mem), Err(Trap::MisalignedFetch), "{inst:#x}");
            assert_eq!(cpu.pc, BASE);
            assert_eq!(cpu.regs, [0; 32], "the link register must not be written");
        }
    }

    #[test]
    fn untaken_branch_ignores_misaligned_target() {
        assert_eq!(run_with(branch(BNE, 1, 2, 2), 5, 5).pc, BASE + 4);
    }

    #[test]
    fn loop_sums_one_to_ten() {
        let add_x1_x1_x2 = 0x0020_80B3;
        let (mut cpu, mem) = setup(&[
            addi(1, 0, 0),         //       sum = 0
            addi(2, 0, 1),         //       i = 1
            addi(3, 0, 10),        //       last = 10
            add_x1_x1_x2,          // loop: sum += i
            addi(2, 2, 1),         //       i += 1
            branch(BGE, 3, 2, -8), //       if last >= i, goto loop
        ]);
        let end = BASE + 6 * 4;

        let mut steps = 0;
        while cpu.pc != end {
            assert!(steps < 100, "program did not finish");
            assert_eq!(cpu.step(&mem), Ok(()));
            steps += 1;
        }

        assert_eq!(cpu.regs[1], 55);
        assert_eq!(steps, 3 + 10 * 3);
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
