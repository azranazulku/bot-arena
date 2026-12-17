//! Loads an ELF file with a partly corrupted header and runs whatever is accepted.
//!
//! Purely random bytes are almost never a valid ELF file. This target therefore builds a
//! valid file around the input's code and then overwrites a few header bytes.
#![no_main]

use bot_arena_fuzz::{FUEL, drive};
use libfuzzer_sys::fuzz_target;
use rv_core::{Memory, Vm};

const HEADERS_SIZE: usize = 52 + 32;

/// Builds an executable with a single segment that is readable, writable and executable.
fn build(code: &[u8]) -> Vec<u8> {
    let base = Memory::PROGRAM_BASE;
    let size = code.len() as u32;
    // Some zeroed space after the code (.bss).
    let mem_size = size + 4096;

    let mut file = b"\x7FELF\x01\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
    file.extend([2, 0, 243, 0]); // e_type = ET_EXEC, e_machine = EM_RISCV
    // e_version, e_entry, e_phoff, e_shoff, e_flags
    for field in [1, base, 52, 0, 0] {
        file.extend(field.to_le_bytes());
    }
    // e_ehsize, e_phentsize, e_phnum, e_shentsize, e_shnum, e_shstrndx
    for field in [52u16, 32, 1, 0, 0, 0] {
        file.extend(field.to_le_bytes());
    }
    // p_type = PT_LOAD, p_offset, p_vaddr, p_paddr, p_filesz, p_memsz, p_flags, p_align
    for field in [1, HEADERS_SIZE as u32, base, base, size, mem_size, 7, 4] {
        file.extend(field.to_le_bytes());
    }
    assert_eq!(file.len(), HEADERS_SIZE);
    file.extend(code);
    file
}

fuzz_target!(|input: &[u8]| {
    // Input layout: patch count, that many (offset, value) pairs, then code.
    let Some((&count, rest)) = input.split_first() else {
        return;
    };
    let Some((patches, code)) = rest.split_at_checked(usize::from(count % 4) * 2) else {
        return;
    };

    let mut file = build(code);
    if count % 4 == 0 {
        assert!(Vm::from_elf(&file).is_ok());
    }
    for &[offset, value] in patches.as_chunks::<2>().0 {
        file[usize::from(offset) % HEADERS_SIZE] = value;
    }
    if let Ok(mut vm) = Vm::from_elf(&file) {
        drive(&mut vm, FUEL);
    }
});
