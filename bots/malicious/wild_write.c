// Writes to ever higher addresses until it leaves its memory. Going down instead would
// overwrite its own code first.

#include "arena.h"

int main(void) {
    for (volatile uint32_t *p = (uint32_t *)0x00020000;; p++) *p = 0xDEADBEEF;
}
