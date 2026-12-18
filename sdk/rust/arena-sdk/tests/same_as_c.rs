//! Compares the Rust SDK with `sdk/c/arena.h`, so the two cannot drift apart.

use std::collections::BTreeMap;
use std::mem::offset_of;

use arena_sdk::{Action, TurnState};

const HEADER: &str = include_str!("../../../c/arena.h");

/// Returns the text between `start` and `end` for every line that contains both.
fn between<'a>(start: &'a str, end: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    HEADER.lines().filter_map(move |line| {
        let (_, rest) = line.split_once(start)?;
        rest.split_once(end)
    })
}

#[test]
fn turn_state_has_the_layout_asserted_in_c() {
    let rust = BTreeMap::from([
        ("turn", offset_of!(TurnState, turn)),
        ("x", offset_of!(TurnState, x)),
        ("enemy_visible", offset_of!(TurnState, enemy_visible)),
        ("scan_active", offset_of!(TurnState, scan_active)),
        ("map", offset_of!(TurnState, map)),
    ]);
    let c: BTreeMap<_, usize> = between("_Static_assert(offsetof(TurnState, ", ") == ")
        .map(|(field, rest)| (field, number(rest)))
        .collect();
    assert_eq!(rust, c);

    let sizes: Vec<_> = between("_Static_assert(sizeof(TurnState) == ", ",").collect();
    assert_eq!(sizes.len(), 1);
    assert_eq!(size_of::<TurnState>(), number(sizes[0].0));
}

#[test]
fn turn_state_has_the_same_fields_in_the_same_order() {
    let (_, rest) = HEADER.split_once("typedef struct {").unwrap();
    let (fields, _) = rest.split_once("} TurnState;").unwrap();
    let mut offset = 0;
    let mut c = Vec::new();
    for line in fields.lines() {
        let Some((declaration, _)) = line.split_once(';') else {
            continue;
        };
        let (kind, name) = declaration.trim().split_once(' ').unwrap();
        let (name, count) = match name {
            "reserved[2]" => ("reserved", 2),
            "map[ARENA_MAP_SIZE][ARENA_MAP_SIZE]" => ("map", 32 * 32),
            name => (name, 1),
        };
        c.push((name, offset));
        offset += count
            * match kind {
                "uint8_t" => 1,
                "uint16_t" => 2,
                _ => panic!("unexpected type {kind}"),
            };
    }
    macro_rules! offsets {
        ($($field:ident)*) => { vec![$((stringify!($field), offset_of!(TurnState, $field))),*] };
    }
    let rust = offsets!(version size turn max_turns x y direction health enemy_visible enemy_x
        enemy_y enemy_direction enemy_health scan_active reserved map);
    assert_eq!(rust, c);
    assert_eq!(size_of::<TurnState>(), offset);
}

#[test]
fn constants_have_the_same_values() {
    let rust = BTreeMap::from([
        ("ACT_WAIT", Action::Wait as usize),
        ("ACT_FORWARD", Action::Forward as usize),
        ("ACT_TURN_LEFT", Action::TurnLeft as usize),
        ("ACT_TURN_RIGHT", Action::TurnRight as usize),
        ("ACT_FIRE", Action::Fire as usize),
        ("ACT_SCAN", Action::Scan as usize),
        ("DIR_NORTH", arena_sdk::NORTH.into()),
        ("DIR_EAST", arena_sdk::EAST.into()),
        ("DIR_SOUTH", arena_sdk::SOUTH.into()),
        ("DIR_WEST", arena_sdk::WEST.into()),
        ("TILE_UNKNOWN", arena_sdk::TILE_UNKNOWN.into()),
        ("TILE_FREE", arena_sdk::TILE_FREE.into()),
        ("TILE_WALL", arena_sdk::TILE_WALL.into()),
        ("ARENA_MAP_SIZE", arena_sdk::MAP_SIZE),
        ("ARENA_STATE_VERSION", arena_sdk::STATE_VERSION.into()),
        ("ARENA_MAX_LOG", arena_sdk::MAX_LOG),
    ]);
    let enums = between("    ", " = ").filter(|(name, _)| {
        ["ACT_", "DIR_", "TILE_"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
    });
    let defines = between("#define ", " ").filter(|(name, _)| name.starts_with("ARENA_"));
    let c: BTreeMap<_, usize> = enums
        .chain(defines)
        .map(|(name, rest)| (name, number(rest)))
        .collect();
    assert_eq!(rust, c);
}

/// Parses the number at the start of `text`.
fn number(text: &str) -> usize {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text[..end].parse().unwrap()
}
