// Drives around at random and fires when the enemy is straight ahead.

#include "arena.h"

static TurnState s;

// Offsets of the tile in front of the tank, by direction.
static const int8_t DX[4] = {0, 1, 0, -1};
static const int8_t DY[4] = {-1, 0, 1, 0};

static int front_is_free(void) {
    int x = s.x + DX[s.direction], y = s.y + DY[s.direction];
    if (x < 0 || y < 0 || x >= ARENA_MAP_SIZE || y >= ARENA_MAP_SIZE) return 0;
    return s.map[y][x] == TILE_FREE;
}

static int enemy_is_ahead(void) {
    if (!s.enemy_visible) return 0;
    int dx = s.enemy_x - s.x, dy = s.enemy_y - s.y;
    // No sideways offset. The enemy is in view, so it cannot be behind the tank.
    return dx * DY[s.direction] == dy * DX[s.direction];
}

int main(void) {
    for (;;) {
        arena_get_state(&s, sizeof s);
        uint32_t roll = arena_random() % 8;

        if (enemy_is_ahead()) arena_yield(ACT_FIRE);
        else if (front_is_free() && roll >= 2) arena_yield(ACT_FORWARD);
        else arena_yield(roll % 2 ? ACT_TURN_LEFT : ACT_TURN_RIGHT);
    }
}
