# Entry point of every bot. The loader has already set up the stack pointer, and .bss is
# zeroed. If main returns, the tank waits for the rest of the match.

    .section .text.start, "ax", @progbits
    .globl _start
_start:
    call main
1:
    li a0, 0            # ACT_WAIT
    li a7, 1            # yield
    ecall
    j 1b
