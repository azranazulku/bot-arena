// Writes to ever lower addresses until it leaves its memory.

#include "arena.h"

int main(void) {
    for (volatile uint32_t *p = (uint32_t *)0x00020000;; p--) *p = 0xDEADBEEF;
}
