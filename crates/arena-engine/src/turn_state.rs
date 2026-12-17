//! The state a bot receives from the `get_state` call.
//!
//! The layout is part of the bot ABI and must match `TurnState` in `sdk/c/arena.h`. All
//! values are unsigned and little-endian, and there is no hidden padding.
//!
//! | Offset | Size | Field |
//! | --- | --- | --- |
//! | 0 | 2 | `version`: [`TURN_STATE_VERSION`] |
//! | 2 | 2 | `size`: [`TURN_STATE_SIZE`] |
//! | 4 | 2 | `turn`: the turn being decided, starting at 1 |
//! | 6 | 2 | `max_turns` |
//! | 8 | 1 | `x`, growing to the east |
//! | 9 | 1 | `y`, growing to the south |
//! | 10 | 1 | `direction`: 0 north, 1 east, 2 south, 3 west |
//! | 11 | 1 | `health` |
//! | 12 | 1 | `enemy_visible`: 1 if the opponent is in view; otherwise the next four are 0 |
//! | 13 | 1 | `enemy_x` |
//! | 14 | 1 | `enemy_y` |
//! | 15 | 1 | `enemy_direction` |
//! | 16 | 1 | `enemy_health` |
//! | 17 | 1 | `scan_active`: 1 if the last action was a scan |
//! | 18 | 2 | reserved, 0 |
//! | 20 | 1024 | `map[y][x]`: 0 not in view, 1 free, 2 wall |
//!
//! Later versions may only append fields. A bot passes the size it was compiled with and
//! receives at most that many bytes, so older bots keep working.

use crate::vision::can_see;
use crate::{Game, MAP_SIZE, MAX_TURNS, Player, Pos};

pub const TURN_STATE_VERSION: u16 = 1;
/// Size of the encoded state in bytes.
pub const TURN_STATE_SIZE: u16 = 20 + MAP_SIZE as u16 * MAP_SIZE as u16;

const TILE_UNKNOWN: u8 = 0;
const TILE_FREE: u8 = 1;
const TILE_WALL: u8 = 2;

/// Encodes what `player` knows before choosing the next action.
pub(crate) fn encode(game: &Game, player: Player) -> Vec<u8> {
    let map = game.map();
    let (own, enemy) = game.tanks_seen_by(player);

    let mut state = Vec::with_capacity(usize::from(TURN_STATE_SIZE));
    for field in [
        TURN_STATE_VERSION,
        TURN_STATE_SIZE,
        game.turns_played().saturating_add(1),
        MAX_TURNS,
    ] {
        state.extend(field.to_le_bytes());
    }
    state.extend([own.pos.x, own.pos.y, own.direction as u8, own.health]);
    state.extend(if can_see(map, &own, enemy.pos) {
        let Pos { x, y } = enemy.pos;
        [1, x, y, enemy.direction as u8, enemy.health]
    } else {
        [0; 5]
    });
    state.extend([u8::from(own.scanning), 0, 0]);
    for y in 0..MAP_SIZE {
        for x in 0..MAP_SIZE {
            let pos = Pos { x, y };
            state.push(match can_see(map, &own, pos) {
                false => TILE_UNKNOWN,
                true if map.is_wall(pos) => TILE_WALL,
                true => TILE_FREE,
            });
        }
    }
    state
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::{Action, Direction, Map};

    const MAP_OFFSET: usize = 20;

    fn game() -> Game {
        let mut map = Map::empty();
        map.set_wall(Pos { x: 7, y: 9 });
        Game::with_map(
            map,
            [
                (Pos { x: 5, y: 9 }, Direction::East),
                (Pos { x: 9, y: 6 }, Direction::South),
            ],
        )
    }

    fn tile(state: &[u8], x: usize, y: usize) -> u8 {
        state[MAP_OFFSET + y * 32 + x]
    }

    #[test]
    fn layout_is_fixed() {
        let mut game = game();
        // Player two fires and misses; nothing else changes.
        game.step([Action::Wait, Action::Fire]);
        let state = encode(&game, Player::One);
        assert_eq!(state.len(), 1044);
        assert_eq!(
            state[..MAP_OFFSET],
            [
                1, 0, // version
                0x14, 0x04, // size = 1044
                2, 0, // turn
                0xF4, 0x01, // max_turns = 500
                5, 9, 1, 3, // x, y, direction, health
                1, 9, 6, 2, 3, // enemy_visible, enemy_x, enemy_y, direction, health
                0, 0, 0, // scan_active, reserved
            ]
        );
    }

    #[test]
    fn map_contains_only_tiles_in_view() {
        let state = encode(&game(), Player::One);
        assert_eq!(tile(&state, 5, 9), TILE_FREE); // own tile
        assert_eq!(tile(&state, 6, 9), TILE_FREE);
        assert_eq!(tile(&state, 7, 9), TILE_WALL);
        assert_eq!(tile(&state, 8, 9), TILE_UNKNOWN); // behind the wall
        assert_eq!(tile(&state, 4, 9), TILE_UNKNOWN); // behind the tank
        assert_eq!(tile(&state, 9, 6), TILE_FREE); // the opponent's tile
    }

    #[test]
    fn hidden_opponent_is_not_revealed() {
        let mut game = game();
        game.step([Action::TurnLeft, Action::Wait]);
        game.step([Action::TurnLeft, Action::Wait]);
        let state = encode(&game, Player::One);
        assert_eq!(state[12..17], [0; 5]);

        game.step([Action::Scan, Action::Wait]);
        let state = encode(&game, Player::One);
        assert_eq!(state[12..18], [1, 9, 6, 2, 3, 1]);
    }

    #[test]
    fn each_player_sees_their_own_side() {
        let state = encode(&game(), Player::Two);
        assert_eq!(state[8..12], [9, 6, 2, 3]);
        // The first tank is four tiles to the west but only three to the south.
        assert_eq!(state[12], 0);
    }
}
