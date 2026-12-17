#include "arena.h"

int main(void) {
    static TurnState s;
    for (;;) {
        arena_get_state(&s, sizeof s);

        if (s.enemy_visible) {
            arena_yield(ACT_FIRE);
        } else if (arena_random() % 4 == 0) {
            arena_yield(ACT_TURN_RIGHT);
        } else {
            arena_yield(ACT_FORWARD);
        }
    }
}
