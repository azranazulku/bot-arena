use crate::rng::Rng;

/// Width and height of the map in tiles.
pub const MAP_SIZE: u8 = 32;

/// Selects the random stream for map generation. Streams 1 and 2 belong to the bots.
const MAP_STREAM: u64 = 0;
/// Wall pieces placed per half of the map.
const WALL_PIECES: u8 = 22;
/// A wall piece is this many tiles long at most, and at least 2.
const MAX_WALL_LENGTH: u8 = 6;
/// Tiles around a starting position that are kept free of walls.
const CLEAR_RADIUS: u8 = 2;
/// Layouts to try before settling for a map without walls.
const MAX_ATTEMPTS: u32 = 100;

/// A tile position. `x` grows to the east and `y` to the south.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub x: u8,
    pub y: u8,
}

impl Pos {
    /// Returns the next tile in `direction`, or `None` at the edge of the map.
    pub fn step(self, direction: Direction) -> Option<Self> {
        let Self { x, y } = self;
        let (x, y) = match direction {
            Direction::North => (x, y.checked_sub(1)?),
            Direction::East => (x.checked_add(1)?, y),
            Direction::South => (x, y.checked_add(1)?),
            Direction::West => (x.checked_sub(1)?, y),
        };
        (x < MAP_SIZE && y < MAP_SIZE).then_some(Self { x, y })
    }

    /// Rotates the position by 180 degrees around the centre of the map.
    fn mirrored(self) -> Self {
        Self {
            x: (MAP_SIZE - 1).saturating_sub(self.x),
            y: (MAP_SIZE - 1).saturating_sub(self.y),
        }
    }
}

/// The direction a tank faces. The values are part of the bot ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    North = 0,
    East = 1,
    South = 2,
    West = 3,
}

impl Direction {
    pub const ALL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];

    pub fn left(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::East => Self::North,
            Self::South => Self::East,
            Self::West => Self::South,
        }
    }

    pub fn right(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }
}

/// The walls of the arena. Everything outside the map also counts as a wall.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    /// One row per entry; bit `x` is set if the tile is a wall.
    rows: [u32; MAP_SIZE as usize],
}

impl Map {
    /// Where the two tanks start.
    pub const STARTS: [Pos; 2] = [Pos { x: 3, y: 3 }, Pos { x: 28, y: 28 }];

    /// Creates a map without walls.
    pub fn empty() -> Self {
        Self {
            rows: [0; MAP_SIZE as usize],
        }
    }

    /// Generates the map for a match.
    ///
    /// The layout is symmetric under a 180-degree rotation, so neither side has an
    /// advantage, and there is always a path between the two starting positions.
    pub fn generate(seed: u64) -> Self {
        let rng = &mut Rng::stream(seed, MAP_STREAM);
        (0..MAX_ATTEMPTS)
            .map(|_| Self::random_layout(rng))
            .find(Self::starts_are_connected)
            .unwrap_or_else(Self::empty)
    }

    pub fn is_wall(&self, pos: Pos) -> bool {
        match self.rows.get(usize::from(pos.y)) {
            Some(row) if pos.x < MAP_SIZE => row >> pos.x & 1 == 1,
            _ => true,
        }
    }

    pub(crate) fn set_wall(&mut self, pos: Pos) {
        if let Some(row) = self.rows.get_mut(usize::from(pos.y))
            && pos.x < MAP_SIZE
        {
            *row |= 1 << pos.x;
        }
    }

    fn random_layout(rng: &mut Rng) -> Self {
        let mut map = Self::empty();
        for _ in 0..WALL_PIECES {
            let mut next = Some(Pos {
                x: rng.below(MAP_SIZE),
                y: rng.below(MAP_SIZE),
            });
            let direction = if rng.below(2) == 0 {
                Direction::East
            } else {
                Direction::South
            };
            for _ in 0..2 + rng.below(MAX_WALL_LENGTH - 1) {
                let Some(pos) = next else { break };
                if !Self::STARTS.iter().any(|&start| is_near(pos, start)) {
                    map.set_wall(pos);
                    map.set_wall(pos.mirrored());
                }
                next = pos.step(direction);
            }
        }
        map
    }

    fn starts_are_connected(&self) -> bool {
        let [start, goal] = Self::STARTS;
        // Marks visited tiles as walls, so each tile is expanded at most once.
        let mut unvisited = self.clone();
        unvisited.set_wall(start);
        let mut pending = vec![start];
        while let Some(pos) = pending.pop() {
            if pos == goal {
                return true;
            }
            for next in Direction::ALL.iter().filter_map(|&dir| pos.step(dir)) {
                if !unvisited.is_wall(next) {
                    unvisited.set_wall(next);
                    pending.push(next);
                }
            }
        }
        false
    }
}

fn is_near(a: Pos, b: Pos) -> bool {
    a.x.abs_diff(b.x) <= CLEAR_RADIUS && a.y.abs_diff(b.y) <= CLEAR_RADIUS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_tiles() -> impl Iterator<Item = Pos> {
        (0..MAP_SIZE).flat_map(|y| (0..MAP_SIZE).map(move |x| Pos { x, y }))
    }

    #[test]
    fn step_moves_one_tile_and_stops_at_the_edge() {
        let pos = Pos { x: 0, y: 31 };
        assert_eq!(pos.step(Direction::North), Some(Pos { x: 0, y: 30 }));
        assert_eq!(pos.step(Direction::East), Some(Pos { x: 1, y: 31 }));
        assert_eq!(pos.step(Direction::South), None);
        assert_eq!(pos.step(Direction::West), None);
    }

    #[test]
    fn turning_left_and_right_are_inverse() {
        assert_eq!(Direction::North.right(), Direction::East);
        assert_eq!(Direction::North.left(), Direction::West);
        for direction in Direction::ALL {
            assert_eq!(direction.left().right(), direction);
            assert_eq!(direction.left().left(), direction.right().right());
        }
    }

    #[test]
    fn outside_of_the_map_is_wall() {
        let map = Map::empty();
        assert!(!map.is_wall(Pos { x: 31, y: 31 }));
        assert!(map.is_wall(Pos { x: 32, y: 0 }));
        assert!(map.is_wall(Pos { x: 0, y: 32 }));
        assert!(map.is_wall(Pos { x: 255, y: 255 }));
    }

    #[test]
    fn generated_maps_depend_only_on_the_seed() {
        assert_eq!(Map::generate(7), Map::generate(7));
        assert_ne!(Map::generate(7), Map::generate(8));
    }

    #[test]
    fn generated_maps_are_fair_and_connected() {
        for seed in 0..500 {
            let map = Map::generate(seed);
            assert!(map.starts_are_connected(), "seed {seed}");
            for pos in all_tiles() {
                assert_eq!(map.is_wall(pos), map.is_wall(pos.mirrored()));
                if Map::STARTS.iter().any(|&start| is_near(pos, start)) {
                    assert!(!map.is_wall(pos));
                }
            }
            let walls = all_tiles().filter(|&pos| map.is_wall(pos)).count();
            assert!((60..300).contains(&walls), "seed {seed}: {walls} walls");
        }
    }

    #[test]
    fn closed_off_start_is_not_connected() {
        let mut map = Map::empty();
        assert!(map.starts_are_connected());
        for x in 0..MAP_SIZE {
            map.set_wall(Pos { x, y: 16 });
        }
        assert!(!map.starts_are_connected());
    }
}
