use crate::vision::can_see;
use crate::{Direction, Map, Pos, turn_state};

/// Health of a tank at the start of a match. A hit costs 1.
pub const MAX_HEALTH: u8 = 3;
/// The match ends after this many turns.
pub const MAX_TURNS: u16 = 500;

/// What a tank does in one turn. The values are part of the bot ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Wait = 0,
    Forward = 1,
    TurnLeft = 2,
    TurnRight = 3,
    Fire = 4,
    Scan = 5,
}

impl Action {
    /// Decodes an action number, or returns `None` if it is undefined.
    pub fn from_number(number: u32) -> Option<Self> {
        Some(match number {
            0 => Self::Wait,
            1 => Self::Forward,
            2 => Self::TurnLeft,
            3 => Self::TurnRight,
            4 => Self::Fire,
            5 => Self::Scan,
            _ => return None,
        })
    }
}

/// One of the two sides of a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Player {
    One,
    Two,
}

/// How a match ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Win(Player),
    Draw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tank {
    pub pos: Pos,
    pub direction: Direction,
    pub health: u8,
    /// Whether the tank scanned in the last turn and now sees in every direction.
    pub scanning: bool,
}

/// The flight of a projectile, for display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shot {
    /// The last free tile the projectile crossed, or the tile of the tank it hit. Equals
    /// the position of the firing tank if a wall is directly in front of it.
    pub end: Pos,
    pub hit: bool,
}

/// The state of a match between two turns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    map: Map,
    tanks: [Tank; 2],
    turns_played: u16,
}

impl Game {
    /// Sets up the match for `seed`.
    pub fn new(seed: u64) -> Self {
        let [first, second] = Map::STARTS;
        Self::with_map(
            Map::generate(seed),
            [(first, Direction::East), (second, Direction::West)],
        )
    }

    pub(crate) fn with_map(map: Map, starts: [(Pos, Direction); 2]) -> Self {
        Self {
            map,
            tanks: starts.map(|(pos, direction)| Tank {
                pos,
                direction,
                health: MAX_HEALTH,
                scanning: false,
            }),
            turns_played: 0,
        }
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn tanks(&self) -> [Tank; 2] {
        self.tanks
    }

    pub fn turns_played(&self) -> u16 {
        self.turns_played
    }

    /// The tanks from one player's point of view: their own, then the opponent's.
    pub fn tanks_seen_by(&self, player: Player) -> (Tank, Tank) {
        let [first, second] = self.tanks;
        match player {
            Player::One => (first, second),
            Player::Two => (second, first),
        }
    }

    /// Encodes what `player` knows before the next turn, in the `TurnState` layout.
    pub fn turn_state(&self, player: Player) -> Vec<u8> {
        turn_state::encode(self, player)
    }

    /// Returns whether the tile at `target` is in view of `player`.
    pub fn can_see(&self, player: Player, target: Pos) -> bool {
        let (own, _) = self.tanks_seen_by(player);
        can_see(&self.map, &own, target)
    }

    /// Returns the result once the match is over.
    pub fn outcome(&self) -> Option<Outcome> {
        let [first, second] = self.tanks.map(|tank| tank.health);
        let is_over = first == 0 || second == 0 || self.turns_played >= MAX_TURNS;
        is_over.then(|| match first.cmp(&second) {
            std::cmp::Ordering::Greater => Outcome::Win(Player::One),
            std::cmp::Ordering::Less => Outcome::Win(Player::Two),
            std::cmp::Ordering::Equal => Outcome::Draw,
        })
    }

    /// Plays one turn with the actions both players chose at the same time.
    ///
    /// Turning and moving come first, then shots; both shots are traced before any damage
    /// is applied, so the order of the players never matters. Returns the shots fired.
    /// Does nothing once the match is over.
    pub fn step(&mut self, actions: [Action; 2]) -> [Option<Shot>; 2] {
        if self.outcome().is_some() {
            return [None; 2];
        }
        self.turns_played += 1;

        let [first_action, second_action] = actions;
        let [first, second] = &mut self.tanks;
        turn(first, first_action);
        turn(second, second_action);

        let first_target = destination(&self.map, first, first_action);
        let second_target = destination(&self.map, second, second_action);
        let same_tile = first_target == second_target;
        let swapped = first_target == second.pos && second_target == first.pos;
        if !same_tile && !swapped {
            first.pos = first_target;
            second.pos = second_target;
        }

        let first_shot =
            (first_action == Action::Fire).then(|| trace(&self.map, first, second.pos));
        let second_shot =
            (second_action == Action::Fire).then(|| trace(&self.map, second, first.pos));
        let hits = |shot: Option<Shot>| u8::from(shot.is_some_and(|shot| shot.hit));
        second.health = second.health.saturating_sub(hits(first_shot));
        first.health = first.health.saturating_sub(hits(second_shot));
        [first_shot, second_shot]
    }
}

fn turn(tank: &mut Tank, action: Action) {
    tank.scanning = action == Action::Scan;
    tank.direction = match action {
        Action::TurnLeft => tank.direction.left(),
        Action::TurnRight => tank.direction.right(),
        _ => tank.direction,
    };
}

/// The tile a tank wants to be on after this turn, ignoring the other tank.
fn destination(map: &Map, tank: &Tank, action: Action) -> Pos {
    match tank.pos.step(tank.direction) {
        Some(next) if action == Action::Forward && !map.is_wall(next) => next,
        _ => tank.pos,
    }
}

/// Follows a projectile until it hits the opponent or is stopped by a wall.
fn trace(map: &Map, from: &Tank, opponent: Pos) -> Shot {
    let mut end = from.pos;
    while let Some(next) = end.step(from.direction) {
        if map.is_wall(next) {
            break;
        }
        end = next;
        if end == opponent {
            return Shot { end, hit: true };
        }
    }
    Shot { end, hit: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::{Fire, Forward, Scan, TurnLeft, TurnRight, Wait};
    use Direction::{East, North, South, West};

    fn pos(x: u8, y: u8) -> Pos {
        Pos { x, y }
    }

    /// A game on an empty map.
    fn game(first: (Pos, Direction), second: (Pos, Direction)) -> Game {
        Game::with_map(Map::empty(), [first, second])
    }

    fn positions(game: &Game) -> [Pos; 2] {
        game.tanks().map(|tank| tank.pos)
    }

    fn health(game: &Game) -> [u8; 2] {
        game.tanks().map(|tank| tank.health)
    }

    #[test]
    fn action_numbers_round_trip() {
        for number in 0..6 {
            assert_eq!(Action::from_number(number).map(|a| a as u32), Some(number));
        }
        assert_eq!(Action::from_number(6), None);
        assert_eq!(Action::from_number(u32::MAX), None);
    }

    #[test]
    fn match_starts_symmetrically() {
        let game = Game::new(1);
        let [first, second] = game.tanks();
        assert_eq!([first.pos, second.pos], Map::STARTS);
        assert_eq!([first.direction, second.direction], [East, West]);
        assert_eq!(health(&game), [3, 3]);
        assert_eq!(game.outcome(), None);
    }

    #[test]
    fn forward_moves_in_the_facing_direction() {
        for (direction, target) in [
            (North, pos(10, 9)),
            (East, pos(11, 10)),
            (South, pos(10, 11)),
            (West, pos(9, 10)),
        ] {
            let mut game = game((pos(10, 10), direction), (pos(20, 20), North));
            game.step([Forward, Wait]);
            assert_eq!(positions(&game), [target, pos(20, 20)]);
        }
    }

    #[test]
    fn turning_changes_direction_without_moving() {
        let mut game = game((pos(10, 10), North), (pos(20, 20), North));
        game.step([TurnLeft, TurnRight]);
        assert_eq!(game.tanks().map(|tank| tank.direction), [West, East]);
        assert_eq!(positions(&game), [pos(10, 10), pos(20, 20)]);
    }

    #[test]
    fn walls_and_the_map_edge_block_movement() {
        let mut map = Map::empty();
        map.set_wall(pos(11, 10));
        let mut game = Game::with_map(map, [(pos(10, 10), East), (pos(31, 5), East)]);
        game.step([Forward, Forward]);
        assert_eq!(positions(&game), [pos(10, 10), pos(31, 5)]);
    }

    #[test]
    fn tanks_cannot_enter_the_same_tile() {
        let mut game = game((pos(10, 10), East), (pos(12, 10), West));
        game.step([Forward, Forward]);
        assert_eq!(positions(&game), [pos(10, 10), pos(12, 10)]);
    }

    #[test]
    fn tanks_cannot_swap_places() {
        let mut game = game((pos(10, 10), East), (pos(11, 10), West));
        game.step([Forward, Forward]);
        assert_eq!(positions(&game), [pos(10, 10), pos(11, 10)]);
    }

    #[test]
    fn a_standing_tank_blocks_the_other() {
        let mut game = game((pos(10, 10), East), (pos(11, 10), West));
        game.step([Forward, Wait]);
        assert_eq!(positions(&game), [pos(10, 10), pos(11, 10)]);
    }

    #[test]
    fn a_tank_may_follow_into_a_tile_that_is_being_left() {
        let mut game = game((pos(10, 10), East), (pos(11, 10), East));
        game.step([Forward, Forward]);
        assert_eq!(positions(&game), [pos(11, 10), pos(12, 10)]);
    }

    #[test]
    fn shots_hit_the_first_tank_in_line() {
        let mut game = game((pos(2, 10), East), (pos(30, 10), North));
        let shots = game.step([Fire, Wait]);
        assert_eq!(health(&game), [3, 2]);
        let shot = Shot {
            end: pos(30, 10),
            hit: true,
        };
        assert_eq!(shots, [Some(shot), None]);
    }

    #[test]
    fn shots_miss_tanks_that_are_not_in_line() {
        let mut game = game((pos(2, 10), East), (pos(30, 11), North));
        let shots = game.step([Fire, Fire]);
        assert_eq!(health(&game), [3, 3]);
        let miss = |x, y| {
            Some(Shot {
                end: pos(x, y),
                hit: false,
            })
        };
        assert_eq!(shots, [miss(31, 10), miss(30, 0)]);
    }

    #[test]
    fn walls_stop_shots() {
        let mut map = Map::empty();
        map.set_wall(pos(15, 10));
        let mut game = Game::with_map(map, [(pos(10, 10), East), (pos(20, 10), West)]);
        let [shot, _] = game.step([Fire, Fire]);
        assert_eq!(health(&game), [3, 3]);
        assert_eq!(shot.map(|shot| shot.end), Some(pos(14, 10)));
    }

    #[test]
    fn movement_is_resolved_before_shots() {
        // The second tank leaves the line of fire in the same turn.
        let mut dodge = game((pos(2, 10), East), (pos(20, 10), South));
        dodge.step([Fire, Forward]);
        assert_eq!(health(&dodge), [3, 3]);
        // Here it drives into it.
        let mut caught = game((pos(2, 10), East), (pos(20, 9), South));
        caught.step([Fire, Forward]);
        assert_eq!(health(&caught), [3, 2]);
    }

    #[test]
    fn last_tank_standing_wins() {
        let mut game = game((pos(2, 10), East), (pos(20, 10), North));
        for _ in 0..2 {
            game.step([Fire, Wait]);
            assert_eq!(game.outcome(), None);
        }
        game.step([Fire, Wait]);
        assert_eq!(game.outcome(), Some(Outcome::Win(Player::One)));
    }

    #[test]
    fn destroying_each_other_in_the_same_turn_is_a_draw() {
        let mut game = game((pos(2, 10), East), (pos(20, 10), West));
        for _ in 0..3 {
            game.step([Fire, Fire]);
        }
        assert_eq!(health(&game), [0, 0]);
        assert_eq!(game.outcome(), Some(Outcome::Draw));
    }

    #[test]
    fn remaining_health_decides_at_the_turn_limit() {
        for (first_turn, expected) in [
            ([Wait, Wait], Outcome::Draw),
            ([Fire, Wait], Outcome::Win(Player::One)),
            ([Wait, Fire], Outcome::Win(Player::Two)),
        ] {
            let mut game = game((pos(2, 10), East), (pos(20, 10), West));
            game.step(first_turn);
            for _ in 1..MAX_TURNS {
                assert_eq!(game.outcome(), None);
                game.step([Wait, Wait]);
            }
            assert_eq!(game.turns_played(), MAX_TURNS);
            assert_eq!(game.outcome(), Some(expected));
        }
    }

    #[test]
    fn nothing_changes_after_the_end() {
        let mut game = game((pos(2, 10), East), (pos(20, 10), North));
        for _ in 0..3 {
            game.step([Fire, Wait]);
        }
        let finished = game.clone();
        assert_eq!(game.step([Forward, Fire]), [None, None]);
        assert_eq!(game, finished);
    }

    #[test]
    fn each_player_sees_from_their_own_tank() {
        let game = game((pos(2, 10), East), (pos(20, 10), North));
        assert!(game.can_see(Player::One, pos(5, 10)));
        assert!(!game.can_see(Player::Two, pos(5, 10)));
        assert!(game.can_see(Player::Two, pos(20, 5)));
    }

    #[test]
    fn scanning_lasts_one_turn() {
        let mut game = game((pos(2, 10), East), (pos(20, 10), North));
        game.step([Scan, Wait]);
        assert_eq!(game.tanks().map(|tank| tank.scanning), [true, false]);
        game.step([Wait, Wait]);
        assert_eq!(game.tanks().map(|tank| tank.scanning), [false, false]);
    }
}
