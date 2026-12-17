// Asks the engine to write the state to an address outside its memory.

#include "arena.h"

int main(void) {
    arena_get_state((TurnState *)0xFFFFFF00, sizeof(TurnState));
    for (;;) arena_yield(ACT_FIRE);
}
