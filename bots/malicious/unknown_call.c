// Makes a call that does not exist.

#include "arena.h"

int main(void) {
    arena_call(0xFFFFFFFF, 1, 2);
    for (;;) arena_yield(ACT_FIRE);
}
