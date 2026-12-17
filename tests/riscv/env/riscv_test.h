// Minimal environment for running riscv-tests in the Bot Arena emulator.
//
// The standard environments set up machine mode through CSRs, which the emulator does not
// have. Here a test is a plain program that reports its result with a single ECALL:
//
//   a7 = 93 (exit)
//   a0 = 0 if every case passed, otherwise the number of the first failing case

#ifndef _BOT_ARENA_RISCV_TEST_H
#define _BOT_ARENA_RISCV_TEST_H

// Holds the number of the running case. The test macros expect this name.
#define TESTNUM gp

// Instruction set selectors; nothing has to be enabled.
#define RVTEST_RV32U
#define RVTEST_RV64U

#define RVTEST_CODE_BEGIN                                               \
        .section .text.init;                                            \
        .globl _start;                                                  \
_start:

// Reached only if a test forgets to report a result.
#define RVTEST_CODE_END                                                 \
        ebreak

#define RVTEST_PASS                                                     \
        li a0, 0;                                                       \
        li a7, 93;                                                      \
        ecall;

#define RVTEST_FAIL                                                     \
        mv a0, TESTNUM;                                                 \
        li a7, 93;                                                      \
        ecall;

#define RVTEST_DATA_BEGIN
#define RVTEST_DATA_END

#endif
