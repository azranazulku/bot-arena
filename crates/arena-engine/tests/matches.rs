//! Plays matches with the compiled bots. Build them with `make -C bots`.

use std::fs;

use arena_engine::{Action, CrashReason, Outcome, Player, Replay, play};
use rv_core::Vm;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn load(name: &str) -> Vm {
    let path = format!("{ROOT}/bots/build/{name}.elf");
    let file = fs::read(&path)
        .unwrap_or_else(|error| panic!("cannot read bot {name} ({error}); run `make -C bots`"));
    Vm::from_elf(&file).unwrap()
}

fn play_bots(seed: u64, first: &str, second: &str) -> Replay {
    play(seed, [load(first), load(second)])
}

#[test]
fn spinner_is_the_example_from_the_design_document() {
    let design = fs::read_to_string(format!("{ROOT}/docs/DESIGN.md")).unwrap();
    let spinner = fs::read_to_string(format!("{ROOT}/bots/spinner.c")).unwrap();
    assert!(design.contains(&format!("```c\n{spinner}```")));
}

#[test]
fn hunter_beats_spinner() {
    const SEEDS: u64 = 25;
    let (mut wins, mut losses) = (0, 0);
    for seed in 0..SEEDS {
        // Play both sides, so a starting position cannot decide the series.
        for (bots, hunter) in [
            (["hunter", "spinner"], Player::One),
            (["spinner", "hunter"], Player::Two),
        ] {
            let replay = play_bots(seed, bots[0], bots[1]);
            assert_eq!(replay.result.crashes, [None, None], "seed {seed}");
            match replay.result.outcome {
                Outcome::Win(winner) if winner == hunter => wins += 1,
                Outcome::Win(_) => losses += 1,
                Outcome::Draw => {}
            }
        }
    }
    println!("{wins} wins and {losses} losses in {} matches", 2 * SEEDS);
    assert!(wins > SEEDS, "only {wins} wins in {} matches", 2 * SEEDS);
    assert!(wins >= 4 * losses, "{wins} wins, {losses} losses");
}

#[test]
fn built_in_bots_never_crash_and_give_reproducible_matches() {
    let bots = ["spinner", "wanderer", "hunter"];
    for first in bots {
        for second in bots {
            let replay = play_bots(42, first, second);
            assert_eq!(replay.result.crashes, [None, None], "{first}, {second}");
            assert_eq!(replay.to_bytes(), play_bots(42, first, second).to_bytes());
            assert_eq!(replay.verify(), Ok(()));
        }
    }
}

#[test]
fn malicious_bots_cannot_disturb_a_match() {
    for (name, crash) in [
        ("malicious/infinite_loop", None),
        ("malicious/wild_write", Some(CrashReason::MemoryFault)),
        ("malicious/bad_pointer", Some(CrashReason::MemoryFault)),
        ("malicious/unknown_call", Some(CrashReason::UnknownCall)),
    ] {
        for seed in 0..5 {
            // The opponent is not affected and wins against a tank that never acts.
            let first = play_bots(seed, name, "hunter");
            let second = play_bots(seed, "hunter", name);
            assert_eq!(first.result.outcome, Outcome::Win(Player::Two), "{name}");
            assert_eq!(second.result.outcome, Outcome::Win(Player::One), "{name}");

            for (replay, side) in [(first, 0), (second, 1)] {
                assert!(replay.turns.iter().all(|t| t.actions[side] == Action::Wait));
                let reason = replay.result.crashes[side].map(|crash| crash.reason);
                assert_eq!(reason, crash, "{name}");
                assert_eq!(replay.result.crashes[1 - side], None);
                assert_eq!(replay.verify(), Ok(()));
            }
        }
    }
}

#[test]
fn malicious_bots_can_play_each_other() {
    let replay = play_bots(1, "malicious/infinite_loop", "malicious/wild_write");
    assert_eq!(replay.turns.len(), 500);
    assert_eq!(replay.result.outcome, Outcome::Draw);
}
