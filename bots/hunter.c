// Searches for the enemy, lines up a shot and fires.
//
// It remembers every wall it has seen and treats unknown tiles as free. Two tanks facing
// each other lose health equally fast, so it approaches from behind or from the enemy's
// right, and avoids the front and the left. That pays off against tanks that look around
// by turning left: they need three turns to face a tank on their right.

#include "arena.h"

// Turns for which a past sighting is still worth following, and worth firing at.
#define CHASE_TURNS 25
#define FIRE_TURNS 2
// Finding the enemy again within this many turns is not worth a message.
#define QUICK_LOOK_TURNS 2
// Turns spent manoeuvring for a better position before taking any shot available.
#define PATIENCE 40

// Sets of tiles are stored as one bit per tile, with one word per row. That makes the
// path search cheap enough for the instruction budget.
typedef uint32_t Tiles[ARENA_MAP_SIZE];

static const int8_t DX[4] = {0, 1, 0, -1};
static const int8_t DY[4] = {-1, 0, 1, 0};

static TurnState s;
static Tiles walls;

static int enemy_seen;  // whether the fields below are valid
static int enemy_x, enemy_y, enemy_direction, enemy_turn;
static int loss_logged;  // whether the log says that the enemy is out of sight

// What the bot is doing. It logs a message when this changes, not in every turn.
enum {
    STARTING,
    SEARCHING,
    CHASING,
    FLANKING_FRONT_AND_LEFT,
    FLANKING_FRONT,
    CLOSING_IN,
    DODGING,
    AIMING,
    FIRING,
    STUCK,
};
static int activity;

// Messages of this turn, sent together by send_log(). The longest turn needs about 80 of
// the ARENA_MAX_LOG bytes; anything beyond the limit would be dropped.
static char log_text[ARENA_MAX_LOG];
static uint32_t log_size;

static void add_char(char c) {
    if (log_size < sizeof log_text) log_text[log_size++] = c;
}

static void add(const char *text) {
    while (*text) add_char(*text++);
}

// Adds a map coordinate, which has at most two digits.
static void add_number(int number) {
    if (number >= 10) add_char('0' + number / 10);
    add_char('0' + number % 10);
}

static void add_position(const char *text, int x, int y) {
    add(text);
    add("(");
    add_number(x);
    add(",");
    add_number(y);
    add(")");
}

static void send_log(void) {
    if (log_size > 0) arena_log(log_text, log_size);
    log_size = 0;
}

// Returns whether `next` is a change.
static int start(int next) {
    int is_change = activity != next;
    activity = next;
    return is_change;
}

static int in_map(int x, int y) {
    return x >= 0 && y >= 0 && x < ARENA_MAP_SIZE && y < ARENA_MAP_SIZE;
}

static int has(const Tiles tiles, int x, int y) {
    return in_map(x, y) && (tiles[y] >> x & 1);
}

static int is_blocked(int x, int y) {
    return !in_map(x, y) || has(walls, x, y);
}

static int turns_since_sighting(void) {
    return enemy_seen ? s.turn - enemy_turn : 10000;
}

static void observe(void) {
    arena_get_state(&s, sizeof s);
    for (int y = 0; y < ARENA_MAP_SIZE; y++) {
        for (int x = 0; x < ARENA_MAP_SIZE; x++) {
            if (s.map[y][x] == TILE_WALL) walls[y] |= 1u << x;
        }
    }
    if (s.enemy_visible) {
        int is_new = turns_since_sighting() > QUICK_LOOK_TURNS;
        enemy_seen = 1;
        enemy_x = s.enemy_x;
        enemy_y = s.enemy_y;
        enemy_direction = s.enemy_direction;
        enemy_turn = s.turn;
        if (is_new) {
            loss_logged = 0;
            add_position("enemy spotted at ", enemy_x, enemy_y);
            add("\n");
        }
    }
}

// Returns the direction in which a shot would reach the enemy, or -1.
static int firing_direction(void) {
    for (int direction = 0; direction < 4; direction++) {
        int x = s.x, y = s.y;
        do {
            x += DX[direction];
            y += DY[direction];
            if (x == enemy_x && y == enemy_y) return direction;
        } while (!is_blocked(x, y));
    }
    return -1;
}

// Returns how many turns a tank needs to face `wanted`: 0, 1 or 2.
static int turns_to_face(int direction, int wanted) {
    int difference = (wanted - direction) & 3;
    return difference == 3 ? 1 : difference;
}

static uint32_t turn_towards(int direction) {
    return ((direction - s.direction) & 3) == 3 ? ACT_TURN_LEFT : ACT_TURN_RIGHT;
}

// Removes the tiles that a shot from the enemy in `direction` would cross.
static void close_line(Tiles open, int direction) {
    int x = enemy_x + DX[direction], y = enemy_y + DY[direction];
    while (!is_blocked(x, y)) {
        open[y] &= ~(1u << x);
        x += DX[direction];
        y += DY[direction];
    }
}

// What find_path() stays away from.
enum { AVOID_NOTHING, AVOID_FRONT, AVOID_FRONT_AND_LEFT };

// Returns the direction of the first step on a shortest path to the target, or -1.
static int find_path(int target_x, int target_y, int avoid) {
    Tiles open;
    for (int y = 0; y < ARENA_MAP_SIZE; y++) open[y] = ~walls[y];
    if (avoid >= AVOID_FRONT) close_line(open, enemy_direction);
    if (avoid >= AVOID_FRONT_AND_LEFT) close_line(open, (enemy_direction + 3) & 3);

    // Grow the set of reachable tiles from the target until it touches this tank.
    Tiles reached = {0};
    reached[target_y] = 1u << target_x;
    for (;;) {
        // Going straight on is best, then a single turn, then turning around.
        static const uint8_t PREFERENCE[4] = {0, 1, 3, 2};
        for (int i = 0; i < 4; i++) {
            int direction = (s.direction + PREFERENCE[i]) & 3;
            if (has(reached, s.x + DX[direction], s.y + DY[direction])) return direction;
        }

        uint32_t above = 0, changed = 0;
        for (int y = 0; y < ARENA_MAP_SIZE; y++) {
            uint32_t row = reached[y];
            uint32_t below = y + 1 < ARENA_MAP_SIZE ? reached[y + 1] : 0;
            uint32_t grown = row | ((row << 1 | row >> 1 | above | below) & open[y]);
            changed |= grown ^ row;
            reached[y] = grown;
            above = row;
        }
        if (!changed) return -1;
    }
}

static uint32_t follow(int direction) {
    return direction == s.direction ? ACT_FORWARD : turn_towards(direction);
}

// Turns since the last shot or the start of the chase.
static int turns_waited;

// Chooses an action while a shot in `direction` would hit the enemy.
static uint32_t fight(int direction) {
    if (direction == s.direction) {
        turns_waited = 0;
        if (start(FIRING)) add("fire!\n");
        return ACT_FIRE;
    }
    // Which way the enemy would have to turn to face this tank, in quarter turns right.
    int enemy_turns = (direction + 2 - enemy_direction) & 3;
    int is_good_position = enemy_turns == 1 || enemy_turns == 2;
    int can_turn_at_once = turns_to_face(s.direction, direction) == 1;
    int can_leave = !is_blocked(s.x + DX[s.direction], s.y + DY[s.direction]);
    // Driving on leaves the enemy's line of fire.
    if (!is_good_position && can_turn_at_once && can_leave && turns_waited < PATIENCE) {
        if (start(DODGING)) add("flanking: leaving its line of fire\n");
        return ACT_FORWARD;
    }
    if (start(AIMING)) add("turning to aim\n");
    return turn_towards(direction);
}

static uint32_t scan(void) {
    // The first scan is only a quick look, which often finds the enemy again.
    if (turns_since_sighting() > QUICK_LOOK_TURNS && !loss_logged) {
        add("lost the enemy, scanning\n");
        loss_logged = 1;
    }
    return ACT_SCAN;
}

// Logs how the enemy is approached. `avoided` is what the path stays away from.
static void log_approach(int avoided) {
    if (!s.enemy_visible) {
        if (start(CHASING)) {
            add_position("chasing: last seen at ", enemy_x, enemy_y);
            add("\n");
        }
    } else if (avoided == AVOID_FRONT_AND_LEFT) {
        if (start(FLANKING_FRONT_AND_LEFT)) add("flanking: avoiding its front and left\n");
    } else if (avoided == AVOID_FRONT) {
        if (start(FLANKING_FRONT)) add("flanking: avoiding its front\n");
    } else {
        if (start(CLOSING_IN)) add("closing in directly\n");
    }
}

static uint32_t chase(void) {
    turns_waited++;
    int direction = firing_direction();
    if (direction >= 0 && turns_since_sighting() <= FIRE_TURNS) return fight(direction);
    // Look around when the enemy has just slipped out of view.
    if (!s.enemy_visible && !s.scan_active && turns_since_sighting() % 4 == 1) return scan();

    direction = -1;
    int avoid = turns_waited < PATIENCE ? AVOID_FRONT_AND_LEFT : AVOID_FRONT;
    for (; direction < 0 && avoid >= AVOID_NOTHING; avoid--) {
        direction = find_path(enemy_x, enemy_y, avoid);
    }
    if (direction < 0 || (s.x == enemy_x && s.y == enemy_y)) {
        uint32_t action = scan();
        enemy_seen = 0;
        return action;
    }
    log_approach(avoid + 1);  // the loop has already moved on to the next choice
    return follow(direction);
}

static uint32_t search(void) {
    static int has_target, target_x, target_y;
    if (!has_target) {
        // The map is symmetric, so this is where the enemy starts.
        target_x = ARENA_MAP_SIZE - 1 - s.x;
        target_y = ARENA_MAP_SIZE - 1 - s.y;
        has_target = 1;
    }
    const char *reason = 0;  // why the first target was given up
    for (int attempt = 0; attempt < 4; attempt++) {
        int distance_x = target_x - s.x, distance_y = target_y - s.y;
        int arrived = distance_x * distance_x + distance_y * distance_y <= 4;
        int direction = arrived ? -1 : find_path(target_x, target_y, AVOID_NOTHING);
        if (direction >= 0) {
            int is_start = start(SEARCHING);
            if (reason || is_start) {
                add(reason ? reason : "searching");
                add_position(reason ? ", new target " : ": heading to ", target_x, target_y);
                add("\n");
            }
            return follow(direction);
        }
        if (!reason) reason = arrived ? "nobody here" : "no path";
        target_x = arena_random() % ARENA_MAP_SIZE;
        target_y = arena_random() % ARENA_MAP_SIZE;
    }
    if (start(STUCK)) add("no path to any target, scanning\n");
    return ACT_SCAN;
}

int main(void) {
    for (;;) {
        observe();
        uint32_t action = turns_since_sighting() <= CHASE_TURNS ? chase() : search();
        send_log();
        arena_yield(action);
    }
}
