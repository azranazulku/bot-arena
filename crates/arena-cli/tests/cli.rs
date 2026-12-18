//! Runs the `arena-cli` program with the built-in bots. Build them with `make -C bots`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bot(name: &str) -> String {
    let path = format!("{}/../../bots/build/{name}.elf", env!("CARGO_MANIFEST_DIR"));
    assert!(
        Path::new(&path).exists(),
        "bot {name} is not built; run `make -C bots`"
    );
    path
}

fn temp_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn arena(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arena-cli"))
        .args(args)
        .output()
        .unwrap()
}

#[track_caller]
fn assert_succeeds(args: &[&str]) -> String {
    let output = arena(args);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?} failed: {stderr}");
    String::from_utf8(output.stdout).unwrap()
}

#[track_caller]
fn assert_fails(args: &[&str], code: i32, message: &str) {
    let output = arena(args);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{args:?}: {stderr}");
    assert!(stderr.contains(message), "unexpected message: {stderr}");
}

#[test]
fn run_prints_the_result() {
    let (hunter, spinner) = (bot("hunter"), bot("spinner"));
    let output = assert_succeeds(&["run", &hunter, &spinner, "--seed", "2"]);
    assert!(output.starts_with("hunter (A) wins after "), "{output}");
    assert!(output.contains("(seed 2)"));
    assert!(output.contains("B spinner"));
}

#[test]
fn render_draws_every_turn_without_terminal_codes() {
    let (wanderer, spinner) = (bot("wanderer"), bot("spinner"));
    let output = assert_succeeds(&["run", &wanderer, &spinner, "--render"]);
    let turns = output.matches("\nTurn ").count() + 1;
    assert!(output.contains(&format!("after {turns} turns")), "{turns}");
    // When the output is not a terminal, it must not be animated.
    assert!(!output.contains('\x1b'));
}

#[test]
fn saved_replay_can_be_verified_with_and_without_bots() {
    let (hunter, wanderer) = (bot("hunter"), bot("wanderer"));
    let path = temp_file("valid.replay");
    let file = path.to_str().unwrap();
    assert_succeeds(&["run", &hunter, &wanderer, "--seed", "9", "--replay", file]);

    assert!(assert_succeeds(&["verify", file]).contains("bots not checked"));
    assert!(assert_succeeds(&["verify", file, &hunter, &wanderer]).contains("every turn"));
}

#[test]
fn replay_of_another_bot_is_rejected() {
    let (hunter, wanderer, spinner) = (bot("hunter"), bot("wanderer"), bot("spinner"));
    let path = temp_file("other_bot.replay");
    let file = path.to_str().unwrap();
    assert_succeeds(&["run", &hunter, &spinner, "--replay", file]);

    // The record itself is fine, but these bots did not play it.
    assert_succeeds(&["verify", file]);
    // The wanderer starts with the same action as the hunter, but it logs nothing.
    let message = "log a different text in turn 1";
    assert_fails(&["verify", file, &wanderer, &spinner], 1, message);
    let message = "different action in turn 1";
    assert_fails(&["verify", file, &spinner, &hunter], 1, message);
}

#[test]
fn tampered_replay_is_rejected() {
    let (hunter, spinner) = (bot("hunter"), bot("spinner"));
    let path = temp_file("tampered.replay");
    let file = path.to_str().unwrap();
    assert_succeeds(&["run", &hunter, &spinner, "--seed", "2", "--replay", file]);

    // Change the recorded winner.
    let mut bytes = std::fs::read(&path).unwrap();
    let outcome = bytes.len() - 9;
    assert_eq!(bytes[outcome], 1);
    bytes[outcome] = 2;
    std::fs::write(&path, &bytes).unwrap();
    assert_fails(&["verify", file], 1, "the result does not follow");

    bytes.truncate(100);
    std::fs::write(&path, &bytes).unwrap();
    assert_fails(&["verify", file], 1, "truncated");
}

#[test]
fn mistakes_are_explained() {
    let spinner = bot("spinner");
    assert_fails(&["run", &spinner], 2, "exactly two bots");
    assert_fails(&["run", &spinner, "missing.elf"], 1, "missing.elf");
    let not_elf = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    assert_fails(&["run", &spinner, not_elf], 1, "not an ELF file");
    assert_fails(&["verify", &spinner], 1, "not a replay file");
}
