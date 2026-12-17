use crate::Direction;
use crate::{Map, Pos, Tank};

/// How many tiles far a tank can see.
pub(crate) const VISION_RANGE: u8 = 8;

/// Returns whether `tank` sees the tile at `target`, which may itself be a wall.
///
/// A tank sees a 90-degree cone in front of it, or every direction after a scan, up to
/// [`VISION_RANGE`] tiles ahead and to the side. Walls block the view of what is behind
/// them. A tank always sees its own tile.
pub(crate) fn can_see(map: &Map, tank: &Tank, target: Pos) -> bool {
    let dx = i32::from(target.x) - i32::from(tank.pos.x);
    let dy = i32::from(target.y) - i32::from(tank.pos.y);
    if dx.abs().max(dy.abs()) > i32::from(VISION_RANGE) {
        return false;
    }
    let (ahead, sideways) = match tank.direction {
        Direction::North => (-dy, dx),
        Direction::East => (dx, dy),
        Direction::South => (dy, dx),
        Direction::West => (-dx, dy),
    };
    let in_view = tank.scanning || ahead >= sideways.abs();
    in_view && line_is_clear(map, tank.pos, target)
}

/// Checks the tiles strictly between `a` and `b` for walls, along a Bresenham line.
fn line_is_clear(map: &Map, a: Pos, b: Pos) -> bool {
    // Always trace in the same direction: if one tank sees another, the reverse holds too.
    let (from, to) = if a <= b { (a, b) } else { (b, a) };
    let (mut x, mut y) = (i32::from(from.x), i32::from(from.y));
    let (to_x, to_y) = (i32::from(to.x), i32::from(to.y));
    let (dx, dy) = ((to_x - x).abs(), -(to_y - y).abs());
    let (step_x, step_y) = ((to_x - x).signum(), (to_y - y).signum());
    let mut error = dx + dy;
    loop {
        let doubled = 2 * error;
        if doubled >= dy {
            error += dy;
            x += step_x;
        }
        if doubled <= dx {
            error += dx;
            y += step_y;
        }
        if (x, y) == (to_x, to_y) {
            return true;
        }
        // Both coordinates stay between those of `from` and `to`.
        let tile = Pos {
            x: x as u8,
            y: y as u8,
        };
        if map.is_wall(tile) {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{East, North, South, West};

    fn pos(x: u8, y: u8) -> Pos {
        Pos { x, y }
    }

    fn tank(direction: Direction) -> Tank {
        Tank {
            pos: pos(10, 10),
            direction,
            health: 3,
            scanning: false,
        }
    }

    #[test]
    fn cone_points_forward_and_is_90_degrees_wide() {
        let map = Map::empty();
        // Straight ahead, both edges of the cone, just outside of it, and behind.
        for (direction, ahead, edges, outside, behind) in [
            (
                North,
                pos(10, 5),
                [pos(5, 5), pos(15, 5)],
                pos(4, 5),
                pos(10, 11),
            ),
            (
                East,
                pos(15, 10),
                [pos(15, 5), pos(15, 15)],
                pos(15, 4),
                pos(9, 10),
            ),
            (
                South,
                pos(10, 15),
                [pos(5, 15), pos(15, 15)],
                pos(16, 15),
                pos(10, 9),
            ),
            (
                West,
                pos(5, 10),
                [pos(5, 5), pos(5, 15)],
                pos(5, 16),
                pos(11, 10),
            ),
        ] {
            let tank = tank(direction);
            assert!(can_see(&map, &tank, ahead), "{direction:?}");
            assert!(edges.iter().all(|&edge| can_see(&map, &tank, edge)));
            assert!(!can_see(&map, &tank, outside), "{direction:?}");
            assert!(!can_see(&map, &tank, behind), "{direction:?}");
            assert!(can_see(&map, &tank, tank.pos));
        }
    }

    #[test]
    fn range_is_limited() {
        let map = Map::empty();
        assert!(can_see(&map, &tank(East), pos(18, 10)));
        assert!(!can_see(&map, &tank(East), pos(19, 10)));
    }

    #[test]
    fn scanning_reveals_every_direction_within_range() {
        let map = Map::empty();
        let mut tank = tank(North);
        tank.scanning = true;
        for target in [pos(10, 18), pos(2, 10), pos(18, 18), pos(9, 11)] {
            assert!(can_see(&map, &tank, target));
        }
        assert!(!can_see(&map, &tank, pos(10, 19)));
    }

    #[test]
    fn walls_are_visible_but_hide_what_is_behind() {
        let mut map = Map::empty();
        map.set_wall(pos(13, 10));
        let mut tank = tank(East);
        for scanning in [false, true] {
            tank.scanning = scanning;
            assert!(can_see(&map, &tank, pos(12, 10)));
            assert!(can_see(&map, &tank, pos(13, 10)));
            assert!(!can_see(&map, &tank, pos(14, 10)));
        }
    }

    #[test]
    fn line_of_sight_is_symmetric() {
        for seed in 0..20 {
            let map = Map::generate(seed);
            for x in 0..17 {
                for y in 0..17 {
                    let (a, b) = (pos(12, 12), pos(4 + x, 4 + y));
                    assert_eq!(line_is_clear(&map, a, b), line_is_clear(&map, b, a));
                }
            }
        }
    }
}
