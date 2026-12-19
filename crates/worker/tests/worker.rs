//! Tests with a real PostgreSQL and the built-in bots. They are ignored by default, because
//! they need `DATABASE_URL`; see the README. Build the bots first with `make -C bots`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{fs, process, thread};

use arena_engine::{Outcome, Player, Replay};
use arena_runner::match_process::play_match;
use arena_runner::protocol::{Request, Response};
use arena_runner::server::bind;
use arena_store::{BotFiles, NewBot, Store, elo};
use rv_core::Vm;
use sqlx::PgPool;
use worker::Worker;

type Respond = fn(Request) -> Response;

/// Starts a runner that answers with `respond`, and a worker that uses it.
fn worker(pool: &PgPool, respond: Respond) -> Worker {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    // Paths of sockets must be short.
    let dir = PathBuf::from(format!("/tmp/arena-worker-{}-{number}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();

    let socket = dir.join("socket");
    let listener = bind(&socket).unwrap();
    thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            thread::spawn(move || {
                let request = Request::read(&mut stream).unwrap();
                respond(request).write(&mut stream).unwrap();
            });
        }
    });
    Worker {
        store: Store::new(pool.clone()),
        files: BotFiles::new(dir),
        runner: socket,
    }
}

fn honest(request: Request) -> Response {
    play_match(&request)
}

async fn add_bots(worker: &Worker, names: &[&str]) {
    for name in names {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bots/build");
        let program = fs::read(Path::new(path).join(format!("{name}.elf")))
            .unwrap_or_else(|error| panic!("cannot read {name} ({error}); run `make -C bots`"));
        let bot = NewBot {
            name,
            sha256: worker.files.save(&program).unwrap(),
            size: i32::try_from(program.len()).unwrap(),
        };
        let saved = std::future::ready(Ok(()));
        worker.store.set_built_in_bot(bot, saved).await.unwrap();
    }
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn ladder_runs_by_itself(pool: PgPool) {
    let worker = worker(&pool, honest);
    assert!(!worker.step().await.unwrap());
    let names = ["hunter", "sniper", "spinner", "malicious/infinite_loop"];
    add_bots(&worker, &names).await;

    let tasks: Vec<_> = (0..4)
        .map(|_| {
            let worker = worker.clone();
            tokio::spawn(async move {
                let mut played = 0;
                while played < 6 {
                    played += u32::from(worker.step().await.unwrap());
                }
            })
        })
        .collect();
    for task in tasks {
        task.await.unwrap();
    }

    let bots = worker.store.ladder().await.unwrap();
    assert_eq!(bots.iter().map(|bot| bot.games).sum::<i32>(), 2 * 24);
    let ratings: i32 = bots.iter().map(|bot| bot.rating).sum();
    assert_eq!(ratings, 4 * elo::START);
    // The ranking depends on the random pairings and seeds. But only shots cost health, and
    // this bot never fires, so it can never win.
    let matches = worker.store.matches(None, None).await.unwrap();
    let finished: Vec<_> = matches
        .iter()
        .filter(|info| info.status == "finished")
        .collect();
    assert_eq!(finished.len(), 24);
    for info in finished {
        let winner = match info.outcome {
            Some(1) => Some(&info.sides[0].name),
            Some(2) => Some(&info.sides[1].name),
            _ => None,
        };
        assert!(
            winner.is_none_or(|name| name != "malicious/infinite_loop"),
            "{info:?}"
        );
    }
    // Everybody got their turn.
    assert!(bots.iter().all(|bot| bot.games >= 6), "{bots:?}");
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn stored_replay_is_the_match_between_these_bots(pool: PgPool) {
    let worker = worker(&pool, honest);
    add_bots(&worker, &["hunter", "malicious/panic"]).await;
    assert!(worker.step().await.unwrap());

    let info = worker.store.matches(None, None).await.unwrap().remove(0);
    let data = worker.store.replay(info.id).await.unwrap().unwrap();
    let replay = Replay::from_bytes(&data).unwrap();
    let bots = info.sides.each_ref().map(|side| {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bots/build");
        Vm::from_elf(&fs::read(format!("{root}/{}.elf", side.name)).unwrap()).unwrap()
    });
    assert_eq!(replay.verify_with_bots(bots), Ok(()));

    let hunter = usize::from(info.sides[1].name == "hunter");
    assert_eq!(info.outcome, Some(hunter as i16 + 1));
    let crash = info.sides[1 - hunter].crash.as_deref();
    assert_eq!(crash, Some("breakpoint (EBREAK) in turn 1"));
    assert_eq!(info.sides[hunter].crash, None);
}

/// Returns what the runner sent for a match between two built-in bots, changed by `change`.
fn forged(request: &Request, change: fn(&mut Replay)) -> Response {
    let Response::Played(data) = play_match(request) else {
        panic!("the match could not be played");
    };
    let mut replay = Replay::from_bytes(&data).unwrap();
    change(&mut replay);
    Response::Played(replay.to_bytes())
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn answers_of_a_hacked_runner_are_not_stored(pool: PgPool) {
    let responses: [(&str, Respond); 5] = [
        ("truncated", |_| Response::Played(Vec::new())),
        ("not a replay file", |_| Response::Played(vec![0xFF; 1000])),
        ("another match", |request| {
            forged(&request, |replay| replay.seed ^= 1)
        }),
        ("the result does not follow", |request| {
            forged(&request, |replay| {
                replay.result.outcome = match replay.result.outcome {
                    Outcome::Win(Player::One) => Outcome::Win(Player::Two),
                    _ => Outcome::Win(Player::One),
                };
            })
        }),
        ("\u{FFFD}[2J", |_| Response::Failed("\x1b[2J".into())),
    ];
    for (expected, respond) in responses {
        let worker = worker(&pool, respond);
        add_bots(&worker, &["hunter", "spinner"]).await;
        // After three attempts, the match has failed and the next one begins.
        for _ in 0..3 {
            let error = worker.step().await.unwrap_err().to_string();
            assert!(error.contains(expected), "{expected}: {error}");
        }
        let info = worker.store.matches(None, None).await.unwrap().remove(0);
        assert_eq!((info.status.as_str(), info.has_replay), ("failed", false));
    }
    for bot in worker(&pool, honest).store.ladder().await.unwrap() {
        assert_eq!((bot.rating, bot.games), (elo::START, 0));
    }
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn match_waits_until_the_runner_is_back(pool: PgPool) {
    let mut worker = worker(&pool, honest);
    add_bots(&worker, &["hunter", "spinner"]).await;
    let socket = std::mem::replace(&mut worker.runner, "/nonexistent".into());
    worker.step().await.unwrap_err();
    let info = worker.store.matches(None, None).await.unwrap().remove(0);
    assert_eq!(info.status, "queued");

    worker.runner = socket;
    assert!(worker.step().await.unwrap());
    let again = worker.store.match_info(info.id).await.unwrap().unwrap();
    assert_eq!(again.status, "finished");
}
