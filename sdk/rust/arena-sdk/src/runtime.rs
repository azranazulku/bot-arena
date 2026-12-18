//! Startup code and panic handler.

use core::arch::{asm, naked_asm};
use core::panic::PanicInfo;

/// The entry point of every bot. The loader has already set up the stack pointer, and
/// `.bss` is zeroed.
///
/// SAFETY (attributes): No other function is called `_start`, the linker script expects it
/// in this section, and the code below follows the calling convention and never returns.
#[unsafe(naked)]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.start")]
extern "C" fn _start() -> ! {
    naked_asm!(
        "call arena_main", // defined by the entry! macro
        "1:",
        "li a0, 0", // Action::Wait
        "li a7, 1", // yield
        "ecall",
        "j 1b",
    )
}

/// Logs where the bot panicked and crashes it.
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // The message itself is left out, because formatting it would make every bot larger.
    if let Some(location) = info.location() {
        crate::log!("panicked at {}:{}", location.file(), location.line());
    }
    // SAFETY: The engine stops the bot at this instruction, so nothing runs after it.
    unsafe { asm!("ebreak", options(noreturn, nomem, nostack)) }
}
