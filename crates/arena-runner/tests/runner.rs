//! Plays matches through the real program, and lets match processes misbehave.
//! Build the bots first with `make -C bots`.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use std::{env, fs, io, thread};

use arena_engine::{CrashReason, Outcome, Player, Replay, play};
use arena_runner::client;
use arena_runner::protocol::{Request, Response};
use arena_runner::server::{Config, bind, serve};
use rv_core::Vm;

const TIMEOUT: Duration = Duration::from_secs(30);

fn bot(name: &str) -> Vec<u8> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    fs::read(format!("{root}/bots/build/{name}.elf"))
        .unwrap_or_else(|error| panic!("cannot read bot {name} ({error}); run `make -C bots`"))
}

fn request(seed: u64, first: &str, second: &str) -> Request {
    Request {
        seed,
        bots: [bot(first), bot(second)],
    }
}

/// Starts a runner that uses `program` for its matches, and returns its socket.
fn start(name: &str, program: &str, arguments: &[&str], timeout: Duration) -> PathBuf {
    // Paths of sockets must be short.
    let socket = PathBuf::from(format!("/tmp/arena-{name}-{}", std::process::id()));
    let listener = bind(&socket).unwrap();
    let config = Config {
        program: program.into(),
        arguments: arguments.iter().map(ToString::to_string).collect(),
        timeout,
    };
    thread::spawn(move || serve(&listener, 2, &config));
    socket
}

fn start_real(name: &str) -> PathBuf {
    let program = env!("CARGO_BIN_EXE_arena-runner");
    start(name, program, &["match"], TIMEOUT)
}

fn failure(response: io::Result<Response>) -> String {
    match response.unwrap() {
        Response::Failed(reason) => reason,
        Response::Played(_) => panic!("the match should have failed"),
    }
}

#[test]
fn result_is_the_same_as_without_the_runner() {
    let socket = start_real("same");
    let request = request(2, "hunter", "spinner");
    let bots = request
        .bots
        .each_ref()
        .map(|bot| Vm::from_elf(bot).unwrap());
    let expected = Response::Played(play(2, bots).to_bytes());
    assert_eq!(client::play(&socket, &request, TIMEOUT).unwrap(), expected);
}

#[test]
fn malicious_bots_lose_and_the_runner_goes_on() {
    let socket = start_real("malicious");
    thread::scope(|scope| {
        for (name, crash) in [
            ("infinite_loop", None),
            ("wild_write", Some(CrashReason::MemoryFault)),
            ("bad_pointer", Some(CrashReason::MemoryFault)),
            ("unknown_call", Some(CrashReason::UnknownCall)),
            ("panic", Some(CrashReason::Breakpoint)),
        ] {
            let socket = &socket;
            scope.spawn(move || {
                let request = request(1, &format!("malicious/{name}"), "hunter");
                let response = client::play(socket, &request, TIMEOUT).unwrap();
                let Response::Played(replay) = response else {
                    panic!("{name}: {response:?}");
                };
                let result = Replay::from_bytes(&replay).unwrap().result;
                assert_eq!(result.outcome, Outcome::Win(Player::Two), "{name}");
                assert_eq!(result.crashes[0].map(|crash| crash.reason), crash);
            });
        }
    });
}

#[test]
fn invalid_files_are_reported() {
    let socket = start_real("invalid");
    let mut request = request(1, "hunter", "spinner");
    request.bots[1] = b"#!/bin/sh".to_vec();
    let reason = failure(client::play(&socket, &request, TIMEOUT));
    assert_eq!(reason, "invalid bot: not an ELF file");
}

#[test]
fn hanging_process_is_killed() {
    let limit = Duration::from_millis(300);
    // It reads nothing either, so writing the request blocks as well.
    let socket = start("hang", "/bin/sh", &["-c", "exec sleep 60"], limit);
    let begin = Instant::now();
    for _ in 0..3 {
        let reason = failure(client::play(
            &socket,
            &request(1, "hunter", "hunter"),
            TIMEOUT,
        ));
        assert!(reason.contains("took longer"), "{reason}");
    }
    assert!(begin.elapsed() < Duration::from_secs(10));
}

#[test]
fn crashing_or_lying_process_is_only_a_failed_match() {
    for (name, script) in [
        ("exit", "exit 101"),
        ("kill", "kill -9 $$"),
        ("text", "echo hello"),
        ("endless", "exec yes"),
    ] {
        let socket = start(name, "/bin/sh", &["-c", script], TIMEOUT);
        for _ in 0..2 {
            let request = request(1, "hunter", "hunter");
            let reason = failure(client::play(&socket, &request, TIMEOUT));
            assert!(reason.contains("without a result"), "{name}: {reason}");
        }
    }
}

#[test]
fn process_cannot_flood_or_forge_the_log() {
    // The runner logs to the error output of its process. To see it, this test starts itself
    // again and acts as the runner there.
    const NAME: &str = "process_cannot_flood_or_forge_the_log";
    if env::var_os(NAME).is_some() {
        let script = r"printf '\033[2Jfirst\nmatch failed: forged\n' >&2
            head -c 5000000 /dev/zero | tr '\0' x >&2
            printf '\1\5\0\0\0a\nb\033c'";
        let socket = start("log", "/bin/sh", &["-c", script], TIMEOUT);
        let request = request(1, "hunter", "hunter");
        let reason = failure(client::play(&socket, &request, TIMEOUT));
        assert_eq!(reason, "a\u{FFFD}b\u{FFFD}c");
        return;
    }
    let runner = Command::new(env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture"])
        .env(NAME, "1")
        .output()
        .unwrap();
    let log = String::from_utf8(runner.stderr).unwrap();
    assert!(runner.status.success(), "{log:.1000}");
    assert!(log.len() < 10_000, "{} bytes", log.len());
    assert!(!log.contains('\x1B'));
    let line = log.lines().find(|line| line.contains("first")).unwrap();
    assert!(line.starts_with("output of a match process: "), "{line}");
    assert!(line.contains("forged"), "{line}");
}

#[test]
fn process_gets_no_environment() {
    // The test itself always has environment variables.
    let script = "test -z \"$CARGO_PKG_NAME$HOME$DATABASE_URL\" && printf '\\1\\5\\0\\0\\0empty'";
    let socket = start("env", "/bin/sh", &["-c", script], TIMEOUT);
    let request = request(1, "hunter", "hunter");
    assert_eq!(failure(client::play(&socket, &request, TIMEOUT)), "empty");
}

#[test]
fn client_gives_up_on_a_silent_runner() {
    let socket = PathBuf::from(format!("/tmp/arena-silent-{}", std::process::id()));
    let _listener = bind(&socket).unwrap();
    let request = Request {
        seed: 1,
        bots: [vec![], vec![]],
    };
    let begin = Instant::now();
    assert!(client::play(&socket, &request, Duration::from_millis(200)).is_err());
    assert!(begin.elapsed() < Duration::from_secs(5));
}
