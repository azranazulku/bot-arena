// A small freestanding program that checks compiled C code runs in the emulator.
//
// It uses the stack, .data and .bss, then reports its results with a single ECALL:
//   a7 = 93 (exit), a0 = sum of 1..100, a1 = address of `sorted`, a2 = its size in bytes

#include <stdint.h>

#define COUNT 6

// Volatile, so the compiler cannot compute the results at build time.
static volatile int32_t limit = 100;                                  // .data
static volatile int32_t input[COUNT] = {42, -7, 1000, 0, -300, 5};    // .data
static int32_t sorted[COUNT];                                         // .bss

static int32_t sum_up_to(int32_t n) {
    int32_t sum = 0;
    for (int32_t i = 1; i <= n; i++) sum += i;
    return sum;
}

// Insertion sort from `input` into `sorted`.
static void sort_input(void) {
    for (int i = 0; i < COUNT; i++) {
        int32_t value = input[i];
        int j = i;
        for (; j > 0 && sorted[j - 1] > value; j--) sorted[j] = sorted[j - 1];
        sorted[j] = value;
    }
}

_Noreturn static void finish(int32_t sum, const void *data, uint32_t size) {
    register int32_t a0 __asm__("a0") = sum;
    register const void *a1 __asm__("a1") = data;
    register uint32_t a2 __asm__("a2") = size;
    register uint32_t a7 __asm__("a7") = 93;
    __asm__ volatile("ecall" : : "r"(a0), "r"(a1), "r"(a2), "r"(a7) : "memory");
    for (;;) {}
}

// The loader sets up the stack pointer, so no assembly startup code is needed.
_Noreturn void _start(void) {
    sort_input();
    finish(sum_up_to(limit), sorted, sizeof sorted);
}
