#include "arena.h"

int main(void) {
    TurnState s;
    for (;;) {
        arena_get_state(&s, sizeof s);
        if (s.enemy_visible) arena_yield(ACT_FIRE);
        else                 arena_yield(ACT_TURN_LEFT);
    }
}
