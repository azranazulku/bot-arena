//! A strict loader for 32-bit little-endian RISC-V executables.

use std::fmt;

use crate::{Cpu, Memory, Reg};

/// Largest accepted file size in bytes (256 KiB).
const MAX_FILE_SIZE: usize = 256 * 1024;

const FILE_HEADER_SIZE: usize = 52;
const PROGRAM_HEADER_SIZE: usize = 32;

const CLASS_32: u8 = 1;
const LITTLE_ENDIAN: u8 = 1;
const VERSION: u8 = 1;
const OS_ABI_NONE: u8 = 0;
const TYPE_EXECUTABLE: u16 = 2;
const MACHINE_RISCV: u16 = 243;

// Segment types.
const PT_NULL: u32 = 0;
const PT_LOAD: u32 = 1;
const PT_NOTE: u32 = 4;
const PT_PHDR: u32 = 6;
const PT_GNU_EH_FRAME: u32 = 0x6474_E550;
const PT_GNU_STACK: u32 = 0x6474_E551;
const PT_GNU_RELRO: u32 = 0x6474_E552;
const PT_RISCV_ATTRIBUTES: u32 = 0x7000_0003;

/// Segment flag: executable.
const PF_X: u32 = 1;

/// Why an ELF file was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfError {
    /// The file is larger than 256 KiB.
    TooLarge,
    /// The file ends before the data its headers refer to.
    Truncated,
    /// The file does not start with the ELF magic number.
    BadMagic,
    /// Not a 32-bit file.
    UnsupportedClass,
    /// Not little-endian.
    UnsupportedByteOrder,
    /// Unknown ELF version.
    UnsupportedVersion,
    /// Built for a specific operating system rather than the generic ABI.
    UnsupportedOsAbi,
    /// Not a statically linked executable (for example an object file or shared library).
    NotExecutable,
    /// Not built for RISC-V.
    UnsupportedMachine,
    /// Needs a feature outside RV32IM with the soft-float ABI, such as compressed code.
    UnsupportedFlags,
    /// A header has an unexpected size.
    BadHeaderSize,
    /// Contains a segment type the loader does not support.
    UnsupportedSegment,
    /// A segment's file contents are larger than its size in memory.
    BadSegmentSize,
    /// A segment does not fit in guest memory.
    SegmentOutOfRange,
    /// Loadable segments overlap or are not in ascending address order.
    OverlappingSegments,
    /// The entry point is misaligned or outside every executable segment.
    BadEntryPoint,
}

impl fmt::Display for ElfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "the file is larger than 256 KiB",
            Self::Truncated => "the file is truncated",
            Self::BadMagic => "not an ELF file",
            Self::UnsupportedClass => "not a 32-bit ELF file",
            Self::UnsupportedByteOrder => "not a little-endian ELF file",
            Self::UnsupportedVersion => "unknown ELF version",
            Self::UnsupportedOsAbi => "built for a specific operating system",
            Self::NotExecutable => "not a statically linked executable",
            Self::UnsupportedMachine => "not built for RISC-V",
            Self::UnsupportedFlags => "needs more than RV32IM, such as compressed instructions",
            Self::BadHeaderSize => "a header has an unexpected size",
            Self::UnsupportedSegment => "contains an unsupported segment, such as dynamic linking",
            Self::BadSegmentSize => "a segment is larger in the file than in memory",
            Self::SegmentOutOfRange => "a segment does not fit in the bot's memory",
            Self::OverlappingSegments => "segments overlap or are out of order",
            Self::BadEntryPoint => "the entry point is not valid code",
        })
    }
}

impl std::error::Error for ElfError {}

/// Validates `file` and loads it into fresh memory.
///
/// The returned CPU has `pc` at the entry point and `sp` at the top of the stack.
pub(crate) fn load(file: &[u8]) -> Result<(Cpu, Memory), ElfError> {
    if file.len() > MAX_FILE_SIZE {
        return Err(ElfError::TooLarge);
    }
    let header = FileHeader::parse(file)?;
    let table_size = header.segment_count * PROGRAM_HEADER_SIZE;
    let table = slice(file, header.table_offset, table_size)?;

    let mut mem = Memory::new();
    let mut previous_end = 0;
    let mut entry_is_executable = false;

    for entry in table.as_chunks::<PROGRAM_HEADER_SIZE>().0 {
        let segment = Segment::parse(entry)?;
        match segment.kind {
            PT_LOAD => {}
            // Metadata that does not affect how the program is loaded.
            PT_NULL | PT_NOTE | PT_PHDR | PT_GNU_EH_FRAME | PT_GNU_STACK | PT_GNU_RELRO
            | PT_RISCV_ATTRIBUTES => continue,
            _ => return Err(ElfError::UnsupportedSegment),
        }

        if segment.file_size > segment.mem_size {
            return Err(ElfError::BadSegmentSize);
        }
        if segment.mem_size == 0 {
            continue;
        }
        let range = Memory::range(segment.addr, segment.mem_size)
            .map_err(|_| ElfError::SegmentOutOfRange)?;
        if range.start < previous_end {
            return Err(ElfError::OverlappingSegments);
        }
        previous_end = range.end;

        // The rest of the segment (.bss) is already zero in fresh memory.
        let data = slice(file, segment.offset, segment.file_size as usize)?;
        mem.write_bytes(segment.addr, data)
            .map_err(|_| ElfError::SegmentOutOfRange)?;

        if segment.flags & PF_X != 0 && range.contains(&(header.entry as usize)) {
            entry_is_executable = true;
        }
    }

    if !entry_is_executable || !header.entry.is_multiple_of(4) {
        return Err(ElfError::BadEntryPoint);
    }

    let mut cpu = Cpu::new(header.entry);
    cpu.set_reg(Reg::Sp, Memory::STACK_TOP);
    Ok((cpu, mem))
}

/// The fields of the ELF file header that the loader needs.
struct FileHeader {
    entry: u32,
    table_offset: u32,
    segment_count: usize,
}

impl FileHeader {
    fn parse(file: &[u8]) -> Result<Self, ElfError> {
        if array(file, 0)? != *b"\x7FELF" {
            return Err(ElfError::BadMagic);
        }
        let header = slice(file, 0, FILE_HEADER_SIZE)?;

        let [class, byte_order, version, os_abi] = array(header, 4)?;
        if class != CLASS_32 {
            return Err(ElfError::UnsupportedClass);
        }
        if byte_order != LITTLE_ENDIAN {
            return Err(ElfError::UnsupportedByteOrder);
        }
        if version != VERSION || read_u32(header, 20)? != u32::from(VERSION) {
            return Err(ElfError::UnsupportedVersion);
        }
        if os_abi != OS_ABI_NONE {
            return Err(ElfError::UnsupportedOsAbi);
        }
        if read_u16(header, 16)? != TYPE_EXECUTABLE {
            return Err(ElfError::NotExecutable);
        }
        if read_u16(header, 18)? != MACHINE_RISCV {
            return Err(ElfError::UnsupportedMachine);
        }
        if read_u32(header, 36)? != 0 {
            return Err(ElfError::UnsupportedFlags);
        }
        if usize::from(read_u16(header, 40)?) != FILE_HEADER_SIZE
            || usize::from(read_u16(header, 42)?) != PROGRAM_HEADER_SIZE
        {
            return Err(ElfError::BadHeaderSize);
        }

        Ok(Self {
            entry: read_u32(header, 24)?,
            table_offset: read_u32(header, 28)?,
            segment_count: usize::from(read_u16(header, 44)?),
        })
    }
}

/// A program header, which describes one segment.
struct Segment {
    kind: u32,
    /// Position of the contents in the file.
    offset: u32,
    /// Address in guest memory.
    addr: u32,
    file_size: u32,
    mem_size: u32,
    flags: u32,
}

impl Segment {
    fn parse(header: &[u8]) -> Result<Self, ElfError> {
        Ok(Self {
            kind: read_u32(header, 0)?,
            offset: read_u32(header, 4)?,
            addr: read_u32(header, 8)?,
            file_size: read_u32(header, 16)?,
            mem_size: read_u32(header, 20)?,
            flags: read_u32(header, 24)?,
        })
    }
}

/// Returns `len` bytes starting at `offset`. Slicing twice avoids adding untrusted values.
fn slice(data: &[u8], offset: u32, len: usize) -> Result<&[u8], ElfError> {
    data.get(offset as usize..)
        .and_then(|rest| rest.get(..len))
        .ok_or(ElfError::Truncated)
}

fn array<const N: usize>(data: &[u8], offset: u32) -> Result<[u8; N], ElfError> {
    slice(data, offset, N)?
        .try_into()
        .map_err(|_| ElfError::Truncated)
}

fn read_u16(data: &[u8], offset: u32) -> Result<u16, ElfError> {
    array(data, offset).map(u16::from_le_bytes)
}

fn read_u32(data: &[u8], offset: u32) -> Result<u32, ElfError> {
    array(data, offset).map(u32::from_le_bytes)
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{RunOutcome, Vm};

    const BASE: u32 = Memory::PROGRAM_BASE;
    const DATA: u32 = 0x0002_0000;

    const ADDI_X1_X1_1: u32 = 0x0010_8093;
    const ECALL: u32 = 0x0000_0073;

    // File offsets of the header fields that tests overwrite.
    const E_IDENT_CLASS: usize = 4;
    const E_IDENT_DATA: usize = 5;
    const E_IDENT_VERSION: usize = 6;
    const E_IDENT_OSABI: usize = 7;
    const E_TYPE: usize = 16;
    const E_MACHINE: usize = 18;
    const E_VERSION: usize = 20;
    const E_PHOFF: usize = 28;
    const E_FLAGS: usize = 36;
    const E_EHSIZE: usize = 40;
    const E_PHENTSIZE: usize = 42;

    const R: u32 = 4;
    const W: u32 = 2;
    const X: u32 = 1;

    #[derive(Clone)]
    struct Segment {
        kind: u32,
        vaddr: u32,
        data: Vec<u8>,
        memsz: u32,
        flags: u32,
    }

    /// A PT_LOAD segment with code or data that is fully present in the file.
    fn segment(vaddr: u32, words: &[u32], flags: u32) -> Segment {
        let data: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        Segment {
            kind: 1,
            vaddr,
            memsz: data.len() as u32,
            data,
            flags,
        }
    }

    /// Builds an ELF file: file header, program headers, then segment contents.
    fn build(entry: u32, segments: &[Segment]) -> Vec<u8> {
        let mut file = vec![0x7F, b'E', b'L', b'F', 1, 1, 1, 0];
        file.extend([0; 8]); // padding
        file.extend(2u16.to_le_bytes()); // e_type = ET_EXEC
        file.extend(243u16.to_le_bytes()); // e_machine = EM_RISCV
        file.extend(1u32.to_le_bytes()); // e_version
        file.extend(entry.to_le_bytes());
        file.extend(52u32.to_le_bytes()); // e_phoff
        file.extend(0u32.to_le_bytes()); // e_shoff
        file.extend(0u32.to_le_bytes()); // e_flags
        file.extend(52u16.to_le_bytes()); // e_ehsize
        file.extend(32u16.to_le_bytes()); // e_phentsize
        file.extend((segments.len() as u16).to_le_bytes()); // e_phnum
        file.extend([0; 6]); // e_shentsize, e_shnum, e_shstrndx
        assert_eq!(file.len(), 52);

        let mut offset = 52 + 32 * segments.len() as u32;
        for segment in segments {
            let filesz = segment.data.len() as u32;
            for field in [
                segment.kind,
                offset,
                segment.vaddr,
                segment.vaddr, // p_paddr
                filesz,
                segment.memsz,
                segment.flags,
                4, // p_align
            ] {
                file.extend(field.to_le_bytes());
            }
            offset += filesz;
        }
        for segment in segments {
            file.extend(&segment.data);
        }
        file
    }

    /// Adds DATA[0] and DATA[1] on the stack and in .bss, then makes a call.
    fn sample() -> Vec<u8> {
        let code = segment(
            BASE,
            &[
                0x0002_00B7, // lui  x1, 0x20      ; x1 = DATA
                0x0000_A183, // lw   x3, 0(x1)
                0x0040_A203, // lw   x4, 4(x1)
                0x0041_81B3, // add  x3, x3, x4
                0x0030_A423, // sw   x3, 8(x1)     ; .bss
                0xFE21_2E23, // sw   x2, -4(x2)    ; push sp
                ECALL,
            ],
            R | X,
        );
        let mut data = segment(DATA, &[40, 2], R | W);
        data.memsz = 16; // 8 bytes of .bss
        build(BASE, &[code, data])
    }

    /// A minimal valid file with one code segment, as a base for single defects.
    fn minimal() -> Vec<u8> {
        build(BASE, &[segment(BASE, &[ECALL], R | X)])
    }

    fn patched(offset: usize, bytes: &[u8]) -> Vec<u8> {
        let mut file = minimal();
        file[offset..offset + bytes.len()].copy_from_slice(bytes);
        file
    }

    #[track_caller]
    fn assert_rejected(file: &[u8], expected: ElfError) {
        assert_eq!(load(file).err(), Some(expected));
    }

    #[test]
    fn loads_and_runs_a_valid_file() {
        let (mut cpu, mut mem) = load(&sample()).unwrap();
        assert_eq!(cpu.pc, BASE);
        assert_eq!(mem.read_u32(DATA), Ok(40));
        assert_eq!(mem.read_u32(DATA + 4), Ok(2));
        assert_eq!(mem.read_u32(DATA + 8), Ok(0));

        for _ in 0..7 {
            cpu.step(&mut mem).unwrap();
        }
        assert_eq!(mem.read_u32(DATA + 8), Ok(42));
        // The program pushed its initial stack pointer.
        let top = Memory::STACK_TOP;
        assert_eq!(mem.read_u32(top - 4), Ok(top));
    }

    #[test]
    fn vm_runs_a_loaded_file() {
        let mut vm = Vm::from_elf(&sample()).unwrap();
        assert_eq!(vm.run(100), RunOutcome::Ecall);
        assert_eq!(vm.fuel_left(), 93);
    }

    #[test]
    fn entry_point_may_be_inside_the_segment() {
        let code = segment(BASE, &[ADDI_X1_X1_1, ECALL], R | X);
        let (cpu, _) = load(&build(BASE + 4, &[code])).unwrap();
        assert_eq!(cpu.pc, BASE + 4);
    }

    #[test]
    fn accepts_segment_filling_all_of_memory() {
        let mut code = segment(BASE, &[ECALL], R | W | X);
        code.memsz = Memory::STACK_TOP - BASE;
        assert!(load(&build(BASE, &[code])).is_ok());
    }

    #[test]
    fn ignores_segments_that_only_carry_metadata() {
        // PT_NOTE, PT_GNU_STACK and PT_RISCV_ATTRIBUTES, as emitted by common toolchains.
        for kind in [4, 0x6474_E551, 0x7000_0003] {
            let mut extra = segment(0, &[], R);
            extra.kind = kind;
            let file = build(BASE, &[segment(BASE, &[ECALL], R | X), extra]);
            assert!(load(&file).is_ok(), "{kind:#x}");
        }
    }

    #[test]
    fn rejects_wrong_magic() {
        assert_rejected(&patched(0, &[0]), ElfError::BadMagic);
        assert_rejected(b"#!/bin/sh\n", ElfError::BadMagic);
    }

    #[test]
    fn rejects_wrong_architecture() {
        let x86 = 3u16.to_le_bytes();
        assert_rejected(&patched(E_MACHINE, &x86), ElfError::UnsupportedMachine);
    }

    #[test]
    fn rejects_64_bit_elf() {
        assert_rejected(&patched(E_IDENT_CLASS, &[2]), ElfError::UnsupportedClass);
    }

    #[test]
    fn rejects_big_endian_elf() {
        let file = patched(E_IDENT_DATA, &[2]);
        assert_rejected(&file, ElfError::UnsupportedByteOrder);
    }

    #[test]
    fn rejects_unknown_version_and_os_abi() {
        for offset in [E_IDENT_VERSION, E_VERSION] {
            assert_rejected(&patched(offset, &[2]), ElfError::UnsupportedVersion);
        }
        let linux = patched(E_IDENT_OSABI, &[3]);
        assert_rejected(&linux, ElfError::UnsupportedOsAbi);
    }

    #[test]
    fn rejects_files_that_are_not_executables() {
        // ET_REL (object file), ET_DYN (shared library or PIE), ET_CORE
        for e_type in [1, 3, 4] {
            assert_rejected(&patched(E_TYPE, &[e_type]), ElfError::NotExecutable);
        }
    }

    #[test]
    fn rejects_unsupported_isa_flags() {
        // Compressed instructions, single-precision float ABI, RV32E
        for flags in [1, 2, 8] {
            assert_rejected(&patched(E_FLAGS, &[flags]), ElfError::UnsupportedFlags);
        }
    }

    #[test]
    fn rejects_unexpected_header_sizes() {
        for offset in [E_EHSIZE, E_PHENTSIZE] {
            assert_rejected(&patched(offset, &[64]), ElfError::BadHeaderSize);
        }
    }

    #[test]
    fn rejects_truncated_files() {
        let file = sample();
        assert!(load(&file).is_ok());
        for len in 0..file.len() {
            assert_rejected(&file[..len], ElfError::Truncated);
        }
    }

    #[test]
    fn rejects_offsets_past_the_end_of_the_file() {
        const P_OFFSET: usize = 52 + 4;
        for offset in [1000, u32::MAX] {
            let bytes = offset.to_le_bytes();
            assert_rejected(&patched(E_PHOFF, &bytes), ElfError::Truncated);
            assert_rejected(&patched(P_OFFSET, &bytes), ElfError::Truncated);
        }
    }

    #[test]
    fn rejects_files_over_the_size_limit() {
        let mut file = minimal();
        file.resize(MAX_FILE_SIZE, 0);
        assert!(load(&file).is_ok());
        file.push(0);
        assert_rejected(&file, ElfError::TooLarge);
    }

    #[test]
    fn rejects_segments_outside_memory() {
        let code = segment(BASE, &[ECALL], R | X);
        for (vaddr, memsz) in [
            (0, 4),
            (Memory::STACK_TOP - 4, 8), // end is past the stack top
            (Memory::STACK_TOP, 4),
            (DATA, u32::MAX),    // vaddr + memsz overflows
            (u32::MAX - 3, 4),   // ends exactly at 2^32
            (DATA, 0x0010_0000), // larger than the space that is left
        ] {
            let mut data = segment(vaddr, &[7], R | W);
            data.memsz = memsz;
            assert_rejected(
                &build(BASE, &[code.clone(), data]),
                ElfError::SegmentOutOfRange,
            );
        }
        // Starts below the program base but reaches into valid memory.
        let mut low = segment(BASE - 4, &[0, ECALL], R | X);
        low.memsz = 8;
        assert_rejected(&build(BASE, &[low]), ElfError::SegmentOutOfRange);
    }

    #[test]
    fn rejects_segment_larger_in_file_than_in_memory() {
        let mut code = segment(BASE, &[ECALL, ECALL], R | X);
        code.memsz = 4;
        assert_rejected(&build(BASE, &[code]), ElfError::BadSegmentSize);
    }

    #[test]
    fn rejects_overlapping_or_unordered_segments() {
        let code = segment(BASE, &[ECALL, ECALL], R | X);
        let overlapping = segment(BASE + 4, &[7], R | W);
        let adjacent = segment(BASE + 8, &[7], R | W);
        assert_rejected(
            &build(BASE, &[code.clone(), overlapping]),
            ElfError::OverlappingSegments,
        );
        assert_rejected(
            &build(BASE, &[adjacent.clone(), code.clone()]),
            ElfError::OverlappingSegments,
        );
        assert!(load(&build(BASE, &[code, adjacent])).is_ok());
    }

    #[test]
    fn rejects_unsupported_segment_types() {
        // PT_DYNAMIC, PT_INTERP, PT_TLS and an unknown type
        for kind in [2, 3, 7, 0x1234_5678] {
            let mut extra = segment(DATA, &[0], R);
            extra.kind = kind;
            let file = build(BASE, &[segment(BASE, &[ECALL], R | X), extra]);
            assert_rejected(&file, ElfError::UnsupportedSegment);
        }
    }

    #[test]
    fn rejects_bad_entry_points() {
        let segments = [
            segment(BASE, &[ECALL], R | X),
            segment(DATA, &[ECALL], R | W), // not executable
        ];
        for entry in [0, BASE + 2, BASE + 4, DATA, u32::MAX] {
            assert_rejected(&build(entry, &segments), ElfError::BadEntryPoint);
        }
        assert_rejected(&build(BASE, &[]), ElfError::BadEntryPoint);
    }

    #[test]
    fn corrupted_headers_never_panic() {
        let file = minimal();
        for offset in 0..file.len() {
            for value in [0x00, 0x01, 0x7F, 0x80, 0xFF] {
                let mut corrupted = file.clone();
                corrupted[offset] = value;
                if let Ok(mut vm) = Vm::from_elf(&corrupted) {
                    vm.run(100);
                }
            }
        }
    }
}
