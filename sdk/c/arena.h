// Bot Arena SDK for C.
//
// A bot is a normal program: include this header, write `main`, and call arena_yield()
// once per turn. docs/DESIGN.md describes the rules of the game.
//
// Every turn has an instruction budget: 1,000,000 for the first turn and 100,000 for each
// later one. A bot that runs out waits in that turn and continues where it stopped in the
// next one. Invalid arguments and memory errors stop the bot for the rest of the match.

#ifndef ARENA_H
#define ARENA_H

#include <stddef.h>
#include <stdint.h>

#define ARENA_MAP_SIZE 32
#define ARENA_STATE_VERSION 1
// Bytes that can be logged per turn. A longer single message is an error.
#define ARENA_MAX_LOG 256

// Actions for arena_yield().
enum {
    ACT_WAIT = 0,
    ACT_FORWARD = 1,
    ACT_TURN_LEFT = 2,
    ACT_TURN_RIGHT = 3,
    ACT_FIRE = 4,
    ACT_SCAN = 5,  // see in every direction in the next turn
};

// Directions. Turning right adds 1, turning left subtracts 1 (modulo 4).
enum {
    DIR_NORTH = 0,  // y decreases
    DIR_EAST = 1,   // x increases
    DIR_SOUTH = 2,  // y increases
    DIR_WEST = 3,   // x decreases
};

// Values in TurnState.map.
enum {
    TILE_UNKNOWN = 0,  // not in view this turn
    TILE_FREE = 1,
    TILE_WALL = 2,
};

// What the tank knows at the start of a turn. Later versions may only append fields.
typedef struct {
    uint16_t version;  // ARENA_STATE_VERSION
    uint16_t size;     // size of the whole state in bytes
    uint16_t turn;     // the turn being decided, starting at 1
    uint16_t max_turns;

    uint8_t x;
    uint8_t y;
    uint8_t direction;
    uint8_t health;

    uint8_t enemy_visible;  // if 0, the other enemy fields are 0 as well
    uint8_t enemy_x;
    uint8_t enemy_y;
    uint8_t enemy_direction;
    uint8_t enemy_health;

    uint8_t scan_active;  // 1 if the last action was ACT_SCAN
    uint8_t reserved[2];

    uint8_t map[ARENA_MAP_SIZE][ARENA_MAP_SIZE];  // map[y][x], only tiles in view
} TurnState;

// The layout is shared with the engine (crates/arena-engine/src/turn_state.rs).
_Static_assert(offsetof(TurnState, turn) == 4, "TurnState layout");
_Static_assert(offsetof(TurnState, x) == 8, "TurnState layout");
_Static_assert(offsetof(TurnState, enemy_visible) == 12, "TurnState layout");
_Static_assert(offsetof(TurnState, scan_active) == 17, "TurnState layout");
_Static_assert(offsetof(TurnState, map) == 20, "TurnState layout");
_Static_assert(sizeof(TurnState) == 1044, "TurnState layout");

static inline uint32_t arena_call(uint32_t number, uint32_t arg0, uint32_t arg1) {
    register uint32_t a0 __asm__("a0") = arg0;
    register uint32_t a1 __asm__("a1") = arg1;
    register uint32_t a7 __asm__("a7") = number;
    __asm__ volatile("ecall" : "+r"(a0) : "r"(a1), "r"(a7) : "memory");
    return a0;
}

// Ends the turn with one of the ACT_ actions. Returns at the start of the next turn.
static inline void arena_yield(uint32_t action) {
    arena_call(1, action, 0);
}

// Fills `state` and returns the number of bytes written. Pass `sizeof *state` as `size`.
static inline uint32_t arena_get_state(TurnState *state, uint32_t size) {
    return arena_call(2, (uint32_t)state, size);
}

// Returns a random number. The same match always produces the same numbers.
static inline uint32_t arena_random(void) {
    return arena_call(3, 0, 0);
}

// Logs `size` bytes of text, at most ARENA_MAX_LOG. Returns how many were accepted, which
// is less than `size` once the limit of the turn is reached.
static inline uint32_t arena_log(const char *text, uint32_t size) {
    return arena_call(4, (uint32_t)text, size);
}

// Returns how many instructions are left in this turn.
static inline uint32_t arena_fuel_left(void) {
    return arena_call(5, 0, 0);
}

#endif
