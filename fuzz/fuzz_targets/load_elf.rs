//! Feeds arbitrary bytes to the ELF loader.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rv_core::Vm;

fuzz_target!(|file: &[u8]| {
    let _ = Vm::from_elf(file);
});
