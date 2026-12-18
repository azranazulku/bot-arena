//! Checks the values given to JavaScript. Build the bots with `make -C bots`.
//!
//! `compare_with_cli.mjs` checks the compiled WebAssembly module.

use std::fs;

use arena_engine::play;
use arena_wasm::{BrowserMatch, BrowserReplay};
use rv_core::Vm;

fn bot(name: &str) -> Vec<u8> {
    let path = format!("{}/../../bots/build/{name}.elf", env!("CARGO_MANIFEST_DIR"));
    fs::read(path)
        .unwrap_or_else(|error| panic!("cannot read bot {name} ({error}); run `make -C bots`"))
}

fn start(first: &str, second: &str, seed: u64) -> BrowserMatch {
    let battle = BrowserMatch::new(&bot(first), &bot(second), seed);
    battle.unwrap_or_else(|_| panic!("valid bots are accepted"))
}

#[test]
fn match_follows_the_engine() {
    let mut battle = start("hunter", "spinner", 2);
    assert!(battle.replay().is_none());
    let mut last_turn = 0;
    while let Some(frame) = battle.step() {
        last_turn += 1;
        assert_eq!(frame.turn(), last_turn);
    }
    assert_eq!(battle.outcome(), Some(1));

    let bots = ["hunter", "spinner"].map(|name| Vm::from_elf(&bot(name)).unwrap());
    let expected = play(2, bots);
    assert_eq!(usize::from(last_turn), expected.turns.len());
    assert_eq!(battle.replay(), Some(expected.to_bytes()));
}

#[test]
fn first_frame_shows_the_starting_position() {
    let battle = start("hunter", "spinner", 2);
    let frame = battle.current();
    assert_eq!(frame.turn(), 0);
    assert_eq!(frame.tank(0), Some(vec![3, 3, 1, 3]));
    assert_eq!(frame.tank(1), Some(vec![28, 28, 3, 3]));
    assert_eq!(frame.tank(2), None);
    assert_eq!(frame.action(0), None);
    assert_eq!(frame.fuel_left(0), None);
    assert_eq!(frame.shot(0), None);
    assert_eq!(battle.walls().len(), 32 * 32);

    // Tank 0 looks east: it sees the tile in front of it but not the one behind.
    let visible = frame.visible(0).unwrap();
    assert_eq!((visible[3 * 32 + 4], visible[3 * 32 + 2]), (1, 0));
}

#[test]
fn frames_report_fuel_actions_and_crashes() {
    let mut battle = start("spinner", "malicious/unknown_call", 1);
    let frame = battle.step().unwrap();
    assert_eq!(frame.action(0), Some(2)); // turns left
    assert!(frame.fuel_left(0).unwrap() > 900_000);
    assert_eq!(frame.crash(0), None);
    let crash = frame.crash(1).unwrap();
    assert_eq!(crash, "undefined call number in turn 1");
}

#[test]
fn replay_shows_the_same_as_the_match() {
    for (first, second) in [
        ("hunter", "sniper"),
        ("spinner", "malicious/unknown_call"),
        ("malicious/panic", "wanderer"),
    ] {
        let mut battle = start(first, second, 2);
        let live: Vec<_> = std::iter::from_fn(|| battle.step()).collect();
        let mut replay = BrowserReplay::new(&battle.replay().unwrap())
            .unwrap_or_else(|_| panic!("the replay is valid"));
        assert_eq!(replay.walls(), battle.walls());
        assert_eq!(replay.current().crash(1), None);
        let recorded: Vec<_> = std::iter::from_fn(|| replay.step()).collect();
        assert_eq!(recorded.len(), live.len());
        for (a, b) in recorded.iter().zip(&live) {
            assert_eq!(a.turn(), b.turn());
            for player in [0, 1] {
                assert_eq!(a.tank(player), b.tank(player));
                assert_eq!(a.action(player), b.action(player));
                assert_eq!(a.log(player), b.log(player));
                assert_eq!(a.shot(player), b.shot(player));
                assert_eq!(a.crash(player), b.crash(player));
                assert_eq!(a.visible(player), b.visible(player));
                assert_eq!(a.fuel_left(player), None);
            }
        }
        assert_eq!(replay.outcome(), battle.outcome());
    }
}
