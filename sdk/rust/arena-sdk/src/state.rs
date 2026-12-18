/// Side length of the map in tiles.
pub const MAP_SIZE: usize = 32;
/// The value of [`TurnState::version`] this SDK was written for.
pub const STATE_VERSION: u16 = 1;

// Directions. Turning right adds 1, turning left subtracts 1 (modulo 4).

/// `y` decreases.
pub const NORTH: u8 = 0;
/// `x` increases.
pub const EAST: u8 = 1;
/// `y` increases.
pub const SOUTH: u8 = 2;
/// `x` decreases.
pub const WEST: u8 = 3;

// Values in `TurnState::map`.

/// Not in view this turn.
pub const TILE_UNKNOWN: u8 = 0;
/// No wall. A tank may be there.
pub const TILE_FREE: u8 = 1;
/// A wall.
pub const TILE_WALL: u8 = 2;

/// What the tank knows at the start of a turn.
///
/// The layout is shared with the engine and the C SDK, and every bit pattern is valid. Later
/// versions may only append fields.
#[repr(C)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnState {
    /// [`STATE_VERSION`].
    pub version: u16,
    /// Size of the whole state in bytes.
    pub size: u16,
    /// The turn being decided, starting at 1.
    pub turn: u16,
    /// The match ends after this turn.
    pub max_turns: u16,
    /// Column of this tank, growing to the east.
    pub x: u8,
    /// Row of this tank, growing to the south.
    pub y: u8,
    /// [`NORTH`], [`EAST`], [`SOUTH`] or [`WEST`].
    pub direction: u8,
    /// Hits left before this tank is destroyed.
    pub health: u8,
    /// 1 if the enemy is in view. If 0, the other enemy fields are 0 as well.
    pub enemy_visible: u8,
    /// Column of the enemy.
    pub enemy_x: u8,
    /// Row of the enemy.
    pub enemy_y: u8,
    /// Direction of the enemy.
    pub enemy_direction: u8,
    /// Health of the enemy.
    pub enemy_health: u8,
    /// 1 if the last action was [`Action::Scan`](crate::Action::Scan).
    pub scan_active: u8,
    /// Always 0.
    pub reserved: [u8; 2],
    /// `map[y][x]` is one of the `TILE_` constants. Only tiles in view are known.
    pub map: [[u8; MAP_SIZE]; MAP_SIZE],
}

impl TurnState {
    pub(crate) const EMPTY: Self = Self {
        version: 0,
        size: 0,
        turn: 0,
        max_turns: 0,
        x: 0,
        y: 0,
        direction: 0,
        health: 0,
        enemy_visible: 0,
        enemy_x: 0,
        enemy_y: 0,
        enemy_direction: 0,
        enemy_health: 0,
        scan_active: 0,
        reserved: [0; 2],
        map: [[0; MAP_SIZE]; MAP_SIZE],
    };
}

// Checked in every build, with the same values as in sdk/c/arena.h. The tests compare the
// two files.
const _: () = {
    use core::mem::offset_of;
    assert!(offset_of!(TurnState, turn) == 4);
    assert!(offset_of!(TurnState, x) == 8);
    assert!(offset_of!(TurnState, enemy_visible) == 12);
    assert!(offset_of!(TurnState, scan_active) == 17);
    assert!(offset_of!(TurnState, map) == 20);
    assert!(size_of::<TurnState>() == 1044);
};
