//! Shoots from a distance and waits in long corridors instead of chasing the enemy.
//!
//! A shot has unlimited range, but a tank sees only 8 tiles far. So the sniper first looks
//! for a place that is in line with the enemy's starting position, if possible out of its
//! sight, and fires at it unseen. After that it waits at the end of a long corridor, looks
//! around, and fires when the enemy comes into line. It moves on if nobody comes or if it
//! is hit.

#![no_std]
#![no_main]

use arena_sdk::{Action, MAP_SIZE, TILE_UNKNOWN, TILE_WALL, TurnState, get_state, yield_action};

arena_sdk::entry!(main);

/// How far a tank can see.
const SIGHT: i32 = 8;
/// Longest distance for shots at an enemy that is out of sight. From here, every tile up to
/// the enemy's start is known: one half by looking, the other because the map is symmetric.
const LONG_SHOT: i32 = 2 * SIGHT;
/// Shots at a tile where the enemy is only assumed to be. Three destroy a tank.
const BLIND_SHOTS: u8 = 4;
/// How many tiles of detour it is worth to stay out of the enemy's sight.
const STEALTH: i32 = 12;
/// Turns to wait in one place.
const PATIENCE: u16 = 40;
/// Turns to wait until an enemy in view comes into line, before moving into line itself.
const STANDOFF: u16 = 3;
/// Turns after which an enemy that was out of view counts as a new one.
const MEMORY: u16 = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Pos {
    x: i32,
    y: i32,
}

impl Pos {
    /// The tile `distance` steps away. Directions are numbered as in the SDK.
    fn step(self, direction: u8, distance: i32) -> Self {
        let Self { x, y } = self;
        match direction {
            arena_sdk::NORTH => Self { x, y: y - distance },
            arena_sdk::EAST => Self { x: x + distance, y },
            arena_sdk::SOUTH => Self { x, y: y + distance },
            _ => Self { x: x - distance, y },
        }
    }

    /// The tile that looks the same on the symmetric map.
    fn mirrored(self) -> Self {
        let last = MAP_SIZE as i32 - 1;
        Self {
            x: last - self.x,
            y: last - self.y,
        }
    }

    fn distance(self, other: Self) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs()
    }
}

const UNREACHABLE: u8 = u8::MAX;

/// The number of steps from a starting tile to every other tile.
struct Distances([[u8; MAP_SIZE]; MAP_SIZE]);

impl Distances {
    fn get(&self, pos: Pos) -> u8 {
        let row = usize::try_from(pos.y).ok().and_then(|y| self.0.get(y));
        let tile = row.and_then(|row| row.get(usize::try_from(pos.x).ok()?));
        tile.copied().unwrap_or(UNREACHABLE)
    }
}

/// The walls seen so far, with one bit per tile and one word per row. Other tiles are
/// assumed to be free.
struct Walls([u32; MAP_SIZE]);

impl Walls {
    fn add(&mut self, pos: Pos) {
        if let Some(row) = usize::try_from(pos.y).ok().and_then(|y| self.0.get_mut(y)) {
            *row |= 1 << pos.x;
        }
    }

    fn is_free(&self, pos: Pos) -> bool {
        let row = usize::try_from(pos.y).ok().and_then(|y| self.0.get(y));
        (0..MAP_SIZE as i32).contains(&pos.x) && row.is_some_and(|row| row >> pos.x & 1 == 0)
    }

    /// Returns the direction of a shot from `from` that would reach `to`.
    fn line(&self, from: Pos, to: Pos) -> Option<u8> {
        let direction = match (to.x - from.x, to.y - from.y) {
            (0, 0) => return None,
            (0, y) if y < 0 => arena_sdk::NORTH,
            (0, _) => arena_sdk::SOUTH,
            (x, 0) if x < 0 => arena_sdk::WEST,
            (_, 0) => arena_sdk::EAST,
            _ => return None,
        };
        (1..from.distance(to))
            .all(|distance| self.is_free(from.step(direction, distance)))
            .then_some(direction)
    }

    /// Returns the number of steps from `start` to every tile.
    fn distances(&self, start: Pos) -> Distances {
        let mut distances = Distances([[UNREACHABLE; MAP_SIZE]; MAP_SIZE]);
        // Grow the set of reached tiles by one step at a time. Working on whole rows is much
        // cheaper than looking at single tiles.
        let mut reached = [0u32; MAP_SIZE];
        if let Some(row) = reached.get_mut(start.y as usize) {
            *row = 1 << start.x;
        }
        let mut fresh = reached;
        for steps in 0..UNREACHABLE {
            let mut above = 0;
            let mut any = 0;
            for y in 0..MAP_SIZE {
                let mut tiles = fresh[y];
                let below = if y + 1 < MAP_SIZE { fresh[y + 1] } else { 0 };
                let grown = (tiles << 1 | tiles >> 1 | above | below) & !self.0[y] & !reached[y];
                above = tiles;
                while tiles != 0 {
                    distances.0[y][tiles.trailing_zeros() as usize & 31] = steps;
                    tiles &= tiles - 1;
                }
                reached[y] |= grown;
                fresh[y] = grown;
                any |= grown;
            }
            if any == 0 {
                break;
            }
        }
        distances
    }
}

/// Returns the direction of the first step from the start of `distances` to `goal`.
fn first_step(distances: &Distances, goal: Pos) -> Option<u8> {
    let mut pos = goal;
    let mut steps = distances.get(goal);
    if steps == UNREACHABLE {
        return None;
    }
    let mut heading = None;
    while steps > 0 {
        steps -= 1;
        // Walk back towards the start, if possible without a turn.
        let is_back = |&direction: &u8| distances.get(pos.step(direction ^ 2, 1)) == steps;
        let direction = heading.filter(is_back).or_else(|| (0..4).find(is_back))?;
        pos = pos.step(direction ^ 2, 1);
        heading = Some(direction);
    }
    heading
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Plan {
    /// Shoot at a tile where the enemy is assumed to be.
    Shoot { target: Pos, shots: u8 },
    /// Wait at `post` until the enemy comes into line.
    Watch {
        post: Pos,
        direction: u8,
        turns: u16,
    },
}

/// What is known about an enemy that was seen.
#[derive(Clone, Copy)]
struct Sighting {
    pos: Pos,
    /// The turn in which it was seen last.
    turn: u16,
    /// For how many turns it has been seen on the same tile.
    still: u16,
}

struct Sniper {
    state: TurnState,
    walls: Walls,
    plan: Plan,
    health: u8,
    enemy: Option<Sighting>,
}

impl Sniper {
    fn new(state: TurnState) -> Self {
        let target = position(&state).mirrored();
        arena_sdk::log!(
            "enemy starts at ({},{}), looking for a line",
            target.x,
            target.y
        );
        Self {
            health: state.health,
            state,
            walls: Walls([0; MAP_SIZE]),
            plan: Plan::Shoot { target, shots: 0 },
            enemy: None,
        }
    }

    fn observe(&mut self) {
        for (y, row) in (0..).zip(&self.state.map) {
            for (x, &tile) in (0..).zip(row) {
                if tile == TILE_WALL {
                    let pos = Pos { x, y };
                    self.walls.add(pos);
                    self.walls.add(pos.mirrored());
                }
            }
        }
    }

    fn decide(&mut self) -> Action {
        let here = position(&self.state);
        let was_hit = self.state.health < self.health;
        self.health = self.state.health;

        if self.state.enemy_visible != 0 {
            let enemy = self.update_sighting();
            return self.fight(here, enemy);
        }
        let turn = self.state.turn;
        if let Some(enemy) = self.enemy.filter(|enemy| enemy.turn + 1 == turn) {
            self.plan = if enemy.still >= STANDOFF {
                arena_sdk::log!("it stays at ({},{})", enemy.pos.x, enemy.pos.y);
                Plan::Shoot {
                    target: enemy.pos,
                    shots: 0,
                }
            } else {
                Plan::Watch {
                    post: here,
                    direction: main_direction(here, enemy.pos),
                    turns: PATIENCE / 2,
                }
            };
        } else if was_hit {
            arena_sdk::log!("hit from out of sight, moving on");
            self.plan = self.next_watch(here);
        }

        if let Plan::Shoot { target, shots } = self.plan {
            let seen = self.state.map[target.y as usize & 31][target.x as usize & 31];
            if shots < BLIND_SHOTS
                && seen == TILE_UNKNOWN
                && let Some(action) = self.shoot(here, target, shots)
            {
                return action;
            }
            arena_sdk::log!("nobody at ({},{})", target.x, target.y);
            self.plan = self.next_watch(here);
        }
        self.watch(here)
    }

    fn update_sighting(&mut self) -> Sighting {
        let turn = self.state.turn;
        let pos = Pos {
            x: self.state.enemy_x.into(),
            y: self.state.enemy_y.into(),
        };
        let recent = self.enemy.filter(|enemy| turn - enemy.turn <= MEMORY);
        if recent.is_none() {
            arena_sdk::log!("enemy in view at ({},{})", pos.x, pos.y);
        }
        let still = match recent {
            Some(enemy) if enemy.pos == pos => enemy.still + 1,
            _ => 0,
        };
        let enemy = Sighting { pos, turn, still };
        self.enemy = Some(enemy);
        enemy
    }

    /// Acts while the enemy is in view.
    fn fight(&self, here: Pos, enemy: Sighting) -> Action {
        if let Some(direction) = self.walls.line(here, enemy.pos) {
            let is_aimed_at = self.state.enemy_direction == direction ^ 2;
            let sideways = (self.state.direction ^ direction) & 1 == 1;
            let ahead = here.step(self.state.direction, 1);
            // Turning would take a turn and cost a hit. Moving comes before shooting.
            if is_aimed_at && sideways && self.walls.is_free(ahead) {
                return Action::Forward;
            }
            return self.fire(direction);
        }
        if enemy.still >= STANDOFF
            && let Some(action) = self.go_into_line(here, enemy.pos)
        {
            return action;
        }
        // The enemy has to cross one of the two lines. Cover the one it reaches first.
        let direction = main_direction(here, enemy.pos);
        if direction == self.state.direction {
            Action::Scan
        } else {
            self.turn_to(direction)
        }
    }

    /// Fires at a tile where the enemy should be, after finding a place to do so.
    fn shoot(&mut self, here: Pos, target: Pos, shots: u8) -> Option<Action> {
        match self.walls.line(here, target) {
            Some(direction) if self.is_good_line(here, target) => {
                if direction == self.state.direction {
                    if shots == 0 {
                        arena_sdk::log!("firing at ({},{}) from afar", target.x, target.y);
                    }
                    self.plan = Plan::Shoot {
                        target,
                        shots: shots + 1,
                    };
                }
                Some(self.fire(direction))
            }
            _ => self.go_into_line(here, target),
        }
    }

    fn is_good_line(&self, here: Pos, target: Pos) -> bool {
        here.distance(target) <= LONG_SHOT
    }

    /// Moves towards the best place from which a shot would reach `target`.
    fn go_into_line(&self, here: Pos, target: Pos) -> Option<Action> {
        let distances = self.walls.distances(here);
        let mut best = None;
        for direction in 0..4 {
            for distance in 1..=LONG_SHOT {
                let pos = target.step(direction, distance);
                if !self.walls.is_free(pos) {
                    break;
                }
                let steps = distances.get(pos);
                if steps == UNREACHABLE || steps == 0 {
                    continue;
                }
                let cost = i32::from(steps) + if distance > SIGHT { 0 } else { STEALTH };
                if best.is_none_or(|(lowest, _)| cost < lowest) {
                    best = Some((cost, pos));
                }
            }
        }
        let direction = first_step(&distances, best?.1)?;
        let next = here.step(direction, 1);
        if direction == self.state.direction
            && next.distance(target) <= SIGHT
            && let Some(aim) = self.walls.line(next, target)
        {
            // Close to the enemy, only come into line behind its back.
            let is_behind = self.state.enemy_visible != 0 && self.state.enemy_direction == aim;
            return Some(if is_behind {
                Action::Forward
            } else {
                Action::Scan
            });
        }
        Some(self.go(direction))
    }

    fn watch(&mut self, here: Pos) -> Action {
        for _ in 0..2 {
            let Plan::Watch {
                post,
                direction,
                turns,
            } = self.plan
            else {
                break;
            };
            if here != post {
                if let Some(step) = first_step(&self.walls.distances(here), post) {
                    return self.go(step);
                }
            } else if direction != self.state.direction {
                return self.turn_to(direction);
            } else if turns < PATIENCE {
                if turns == 0 {
                    arena_sdk::log!("watching from ({},{})", post.x, post.y);
                }
                self.plan = Plan::Watch {
                    post,
                    direction,
                    turns: turns + 1,
                };
                // Better than waiting: the tank sees in every direction in the next turn.
                return Action::Scan;
            }
            self.plan = self.next_watch(here);
        }
        Action::Scan
    }

    /// Chooses the end of a long corridor that is not too far away.
    ///
    /// This can take more than the budget of one turn. The tank then waits for a turn, which
    /// does not matter here, because no enemy is in view.
    fn next_watch(&self, here: Pos) -> Plan {
        let distances = self.walls.distances(here);
        let mut best = (i32::MIN, here, self.state.direction);
        for direction in 0..4 {
            for lane in 0..MAP_SIZE as i32 {
                // Follow the lane against the direction, and count the free tiles passed.
                let mut length = 0;
                for along in 0..MAP_SIZE as i32 {
                    let last = MAP_SIZE as i32 - 1;
                    let pos = match direction {
                        arena_sdk::NORTH => Pos { x: lane, y: along },
                        arena_sdk::SOUTH => Pos {
                            x: lane,
                            y: last - along,
                        },
                        arena_sdk::WEST => Pos { x: along, y: lane },
                        _ => Pos {
                            x: last - along,
                            y: lane,
                        },
                    };
                    if !self.walls.is_free(pos) {
                        length = 0;
                        continue;
                    }
                    length += 1;
                    let steps = distances.get(pos);
                    if steps == UNREACHABLE || i32::from(steps) < SIGHT {
                        continue;
                    }
                    let score = 2 * length.min(LONG_SHOT) - i32::from(steps);
                    if score > best.0 {
                        best = (score, pos, direction);
                    }
                }
            }
        }
        let (_, post, direction) = best;
        arena_sdk::log!("moving to a corridor at ({},{})", post.x, post.y);
        Plan::Watch {
            post,
            direction,
            turns: 0,
        }
    }

    fn go(&self, direction: u8) -> Action {
        if direction == self.state.direction {
            Action::Forward
        } else {
            self.turn_to(direction)
        }
    }

    fn fire(&self, direction: u8) -> Action {
        if direction == self.state.direction {
            Action::Fire
        } else {
            self.turn_to(direction)
        }
    }

    fn turn_to(&self, direction: u8) -> Action {
        if direction.wrapping_sub(self.state.direction) & 3 == 3 {
            Action::TurnLeft
        } else {
            Action::TurnRight
        }
    }
}

fn position(state: &TurnState) -> Pos {
    Pos {
        x: state.x.into(),
        y: state.y.into(),
    }
}

/// Returns the direction in which `to` is further away.
fn main_direction(from: Pos, to: Pos) -> u8 {
    let (x, y) = (to.x - from.x, to.y - from.y);
    match (x.abs() > y.abs(), x > 0, y > 0) {
        (true, true, _) => arena_sdk::EAST,
        (true, false, _) => arena_sdk::WEST,
        (false, _, true) => arena_sdk::SOUTH,
        (false, _, false) => arena_sdk::NORTH,
    }
}

fn main() {
    let mut sniper = Sniper::new(get_state());
    // Know the surroundings, and with them those of the enemy.
    yield_action(Action::Scan);
    loop {
        sniper.state = get_state();
        sniper.observe();
        let action = sniper.decide();
        yield_action(action);
    }
}
