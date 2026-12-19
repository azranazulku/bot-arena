//! Tests with a real PostgreSQL. Each one gets its own empty database. They are ignored by
//! default, because they need `DATABASE_URL`; see the README.

use std::collections::BTreeSet;
use std::future::{Ready, ready};
use std::time::Duration;
use std::{env, fs, io, process};

use arena_store::{
    AddBotError, BotFiles, Limits, MatchReport, NewBot, RequestMatchError, Store, User, elo, hash,
};
use sqlx::PgPool;

const LIMITS: Limits = Limits {
    active_bots: 2,
    uploads_per_hour: 3,
    requests_per_hour: 2,
    queue_length: 3,
    stored_bytes: 1_000_000,
};

async fn user(store: &Store, github_id: i64) -> User {
    let login = format!("user{github_id}");
    store.sign_in(github_id, &login).await.unwrap()
}

fn new_bot(name: &str) -> NewBot<'_> {
    NewBot {
        name,
        sha256: hash(name.as_bytes()),
        size: 100,
    }
}

/// For bots whose programs are never loaded.
fn saved() -> Ready<io::Result<()>> {
    ready(Ok(()))
}

async fn add_bot(store: &Store, user: &User, name: &str) -> i64 {
    let bot = store
        .add_bot(user.id, new_bot(name), &LIMITS, saved())
        .await;
    bot.unwrap().id
}

/// Adds two users with one bot each and returns the user and the bots.
async fn two_bots(store: &Store) -> (User, i64, i64) {
    let (one, two) = (user(store, 1).await, user(store, 2).await);
    let first = add_bot(store, &one, "first").await;
    let second = add_bot(store, &two, "second").await;
    (one, first, second)
}

fn report(outcome: i16) -> MatchReport<'static> {
    MatchReport {
        outcome,
        turns: 78,
        health: [1, 0],
        crashes: [None, Some("memory access out of range in turn 3".into())],
        replay: b"replay",
    }
}

async fn run(pool: &PgPool, sql: &'static str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn signing_in_again_keeps_the_user(pool: PgPool) {
    let store = Store::new(pool);
    let first = store.sign_in(7, "old-name").await.unwrap();
    let again = store.sign_in(7, "new-name").await.unwrap();
    assert_eq!((again.id, again.login.as_str()), (first.id, "new-name"));
    assert_ne!(store.sign_in(8, "other").await.unwrap().id, first.id);
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn sessions_end_by_logout_and_by_time(pool: PgPool) {
    let store = Store::new(pool.clone());
    let user = user(&store, 1).await;
    let (first, second) = (hash(b"first"), hash(b"second"));
    store.create_session(user.id, &first, 60).await.unwrap();
    store.create_session(user.id, &second, 60).await.unwrap();
    assert_eq!(store.session_user(&first).await.unwrap(), Some(user));
    assert_eq!(store.session_user(&hash(b"guess")).await.unwrap(), None);

    store.delete_session(&first).await.unwrap();
    assert_eq!(store.session_user(&first).await.unwrap(), None);
    assert!(store.session_user(&second).await.unwrap().is_some());

    run(&pool, "UPDATE sessions SET expires_at = now()").await;
    assert_eq!(store.session_user(&second).await.unwrap(), None);
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn bot_limits_hold(pool: PgPool) {
    let store = Store::new(pool.clone());
    let (one, two) = (user(&store, 1).await, user(&store, 2).await);
    let bot = store
        .add_bot(one.id, new_bot("a"), &LIMITS, saved())
        .await
        .unwrap();
    assert_eq!((bot.rating, bot.games), (elo::START, 0));
    assert_eq!(bot.owner.as_deref(), Some("user1"));

    let again = store.add_bot(one.id, new_bot("a"), &LIMITS, saved()).await;
    assert!(matches!(again, Err(AddBotError::NameTaken)), "{again:?}");
    add_bot(&store, &one, "b").await;
    let third = store.add_bot(one.id, new_bot("c"), &LIMITS, saved()).await;
    assert!(matches!(third, Err(AddBotError::TooManyActiveBots)));

    // Only the owner can retire a bot, which makes room for another one.
    assert!(!store.retire_bot(two.id, bot.id).await.unwrap());
    assert!(store.retire_bot(one.id, bot.id).await.unwrap());
    assert!(!store.retire_bot(one.id, bot.id).await.unwrap());
    let next = add_bot(&store, &one, "a").await;
    assert_ne!(next, bot.id);

    // Retired bots still count as uploads.
    store.retire_bot(one.id, next).await.unwrap();
    let fourth = store.add_bot(one.id, new_bot("d"), &LIMITS, saved()).await;
    assert!(matches!(fourth, Err(AddBotError::TooManyUploads)));
    add_bot(&store, &two, "d").await;
    run(
        &pool,
        "UPDATE bots SET created_at = now() - interval '2 hours'",
    )
    .await;
    add_bot(&store, &one, "d").await;
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn simultaneous_uploads_cannot_pass_the_limit(pool: PgPool) {
    let store = Store::new(pool);
    let user = user(&store, 1).await;
    let uploads: Vec<_> = (0..8)
        .map(|number| {
            let store = store.clone();
            tokio::spawn(async move {
                let name = format!("bot{number}");
                store
                    .add_bot(user.id, new_bot(&name), &LIMITS, saved())
                    .await
                    .is_ok()
            })
        })
        .collect();
    let mut accepted = 0;
    for upload in uploads {
        accepted += i64::from(upload.await.unwrap());
    }
    assert_eq!(accepted, LIMITS.active_bots);
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn programs_are_stored_only_for_accepted_bots(pool: PgPool) {
    let store = Store::new(pool);
    let user = user(&store, 1).await;
    add_bot(&store, &user, "a").await;
    let never = async { panic!("the program of a rejected bot was stored") };
    let again = store.add_bot(user.id, new_bot("a"), &LIMITS, never).await;
    assert!(matches!(again, Err(AddBotError::NameTaken)), "{again:?}");

    let full = ready(Err(io::ErrorKind::StorageFull.into()));
    let failed = store.add_bot(user.id, new_bot("b"), &LIMITS, full).await;
    assert!(
        matches!(failed, Err(AddBotError::Database(_))),
        "{failed:?}"
    );
    assert_eq!(store.bots_of(user.id).await.unwrap().len(), 1);
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn cleaning_up_waits_for_uploads_and_keeps_their_files(pool: PgPool) {
    let store = Store::new(pool);
    let dir = env::temp_dir().join(format!("arena-clean-up-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    let files = BotFiles::new(&dir);
    let user = user(&store, 1).await;
    // An upload of the same program failed before, so its file exists and nobody uses it.
    files.save(b"a").unwrap();
    let unused = files.save(b"unused").unwrap();

    let (saving, is_saving) = tokio::sync::oneshot::channel();
    let (finish, may_finish) = tokio::sync::oneshot::channel::<()>();
    let save = async {
        files.save(b"a")?;
        saving.send(()).unwrap();
        may_finish.await.unwrap();
        Ok(())
    };
    let upload = store.add_bot(user.id, new_bot("a"), &LIMITS, save);
    let clean_up = async {
        is_saving.await.unwrap();
        let mut removed = Box::pin(store.remove_unused_files(&files, Duration::ZERO));
        // The bot is not visible to others yet, so cleaning up now would remove its file.
        let early = tokio::time::timeout(Duration::from_millis(300), &mut removed).await;
        assert!(early.is_err(), "{early:?}");
        finish.send(()).unwrap();
        removed.await.unwrap()
    };
    let (bot, removed) = tokio::join!(upload, clean_up);
    assert_eq!((bot.unwrap().name.as_str(), removed), ("a", 1));
    assert!(files.load(&hash(b"a")).is_ok());
    assert!(files.load(&unused).is_err());

    // The files of retired bots stay.
    let bot = store.bots_of(user.id).await.unwrap()[0].id;
    assert!(store.retire_bot(user.id, bot).await.unwrap());
    let removed = store.remove_unused_files(&files, Duration::ZERO).await;
    assert_eq!(removed.unwrap(), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn simultaneous_uploads_of_different_users_cannot_fill_the_storage(pool: PgPool) {
    let store = Store::new(pool);
    // Every program has 100 bytes, so two fit.
    let limits = Limits {
        stored_bytes: 250,
        ..LIMITS
    };
    let mut uploads = Vec::new();
    for number in 0..8 {
        let (store, user) = (store.clone(), user(&store, number).await);
        uploads.push(tokio::spawn(async move {
            let name = format!("bot{number}");
            store
                .add_bot(user.id, new_bot(&name), &limits, saved())
                .await
        }));
    }
    let mut accepted = 0;
    for upload in uploads {
        match upload.await.unwrap() {
            Ok(_) => accepted += 1,
            Err(error) => assert!(matches!(error, AddBotError::StorageFull), "{error:?}"),
        }
    }
    assert_eq!(accepted, 2);
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn built_in_bots_are_replaced_when_they_change(pool: PgPool) {
    let store = Store::new(pool);
    let mut bot = new_bot("hunter");
    store.set_built_in_bot(bot, saved()).await.unwrap();
    let first = store.ladder().await.unwrap();
    store.set_built_in_bot(bot, saved()).await.unwrap();
    assert_eq!(store.ladder().await.unwrap(), first);

    bot.sha256 = hash(b"new version");
    store.set_built_in_bot(bot, saved()).await.unwrap();
    let second = store.ladder().await.unwrap();
    assert_eq!((first.len(), second.len()), (1, 1));
    assert_ne!(first[0].id, second[0].id);
    assert_eq!(second[0].owner, None);
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn requested_match_is_played_without_changing_ratings(pool: PgPool) {
    let store = Store::new(pool);
    let (user, first, second) = two_bots(&store).await;
    let id = store
        .request_match(user.id, first, second, &LIMITS)
        .await
        .unwrap();

    let job = store.take_job().await.unwrap().unwrap();
    assert_eq!(job.id, id);
    assert_eq!(job.bots, [hash(b"first"), hash(b"second")]);
    assert_eq!(store.take_job().await.unwrap(), None);
    assert!(store.finish_job(&job, &report(1)).await.unwrap());
    // Reporting twice changes nothing.
    assert!(!store.finish_job(&job, &report(2)).await.unwrap());

    let info = store.match_info(id).await.unwrap().unwrap();
    assert_eq!((info.status.as_str(), info.outcome), ("finished", Some(1)));
    assert_eq!((info.seed, info.turns), (job.seed, Some(78)));
    assert!(!info.is_rated && info.has_replay);
    assert_eq!(info.sides[0].owner.as_deref(), Some("user1"));
    assert_eq!(info.sides[0].crash, None);
    assert_eq!(info.sides[1].health, Some(0));
    assert!(info.sides[1].crash.is_some());
    assert_eq!(info.sides[1].rating_change, None);
    assert_eq!(store.replay(id).await.unwrap().unwrap(), b"replay");
    for bot in store.ladder().await.unwrap() {
        assert_eq!((bot.rating, bot.games), (elo::START, 0));
    }
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn match_requests_are_checked_and_limited(pool: PgPool) {
    let store = Store::new(pool.clone());
    let (user, first, second) = two_bots(&store).await;
    let request = async |bot, opponent| {
        let result = store.request_match(user.id, bot, opponent, &LIMITS).await;
        result.map(|_| ())
    };
    use RequestMatchError::{NoSuchOpponent, NotYourBot, QueueFull, TooManyRequests};
    assert!(matches!(request(second, first).await, Err(NotYourBot)));
    assert!(matches!(request(first, first).await, Err(NoSuchOpponent)));
    assert!(matches!(request(first, 999).await, Err(NoSuchOpponent)));

    request(first, second).await.unwrap();
    request(first, second).await.unwrap();
    assert!(matches!(request(first, second).await, Err(TooManyRequests)));
    run(
        &pool,
        "UPDATE matches SET created_at = now() - interval '2 hours'",
    )
    .await;
    request(first, second).await.unwrap();
    assert!(matches!(request(first, second).await, Err(QueueFull)));
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn workers_never_get_the_same_match(pool: PgPool) {
    let store = Store::new(pool.clone());
    two_bots(&store).await;
    run(
        &pool,
        "INSERT INTO matches (first_bot, second_bot, seed)
         SELECT a.id, b.id, n FROM bots a, bots b, generate_series(1, 40) n
         WHERE a.name = 'first' AND b.name = 'second'",
    )
    .await;
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let store = store.clone();
            tokio::spawn(async move {
                let mut ids = Vec::new();
                while let Some(job) = store.take_job().await.unwrap() {
                    assert!(store.finish_job(&job, &report(1)).await.unwrap());
                    ids.push(job.id);
                }
                ids
            })
        })
        .collect();
    let mut ids = Vec::new();
    for worker in workers {
        ids.extend(worker.await.unwrap());
    }
    assert_eq!(ids.len(), 40);
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 40);

    // No rating change was lost, and the sum of the ratings is still the same.
    let bots = store.ladder().await.unwrap();
    assert_eq!((bots[0].games, bots[1].games), (40, 40));
    assert_eq!(bots[0].rating + bots[1].rating, 2 * elo::START);
    assert!(bots[0].name == "first" && bots[0].rating > 1400);
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn lost_matches_are_tried_again_and_finally_fail(pool: PgPool) {
    let store = Store::new(pool.clone());
    let (user, first, second) = two_bots(&store).await;
    let id = store
        .request_match(user.id, first, second, &LIMITS)
        .await
        .unwrap();
    let expire = "UPDATE matches SET lease_until = now() - interval '1 second'
                  WHERE status = 'running'";

    let lost = store.take_job().await.unwrap().unwrap();
    run(&pool, expire).await;
    let second_try = store.take_job().await.unwrap().unwrap();
    assert_eq!(second_try.id, id);
    // The first worker comes back too late.
    assert!(!store.finish_job(&lost, &report(1)).await.unwrap());
    store.give_up_job(&lost).await.unwrap();
    assert_eq!(store.take_job().await.unwrap(), None);

    store.give_up_job(&second_try).await.unwrap();
    store.take_job().await.unwrap().unwrap();
    run(&pool, expire).await;
    assert_eq!(store.take_job().await.unwrap(), None);
    let info = store.match_info(id).await.unwrap().unwrap();
    assert_eq!((info.status.as_str(), info.has_replay), ("failed", false));
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn ladder_matches_are_scheduled_one_at_a_time(pool: PgPool) {
    let store = Store::new(pool.clone());
    assert!(!store.schedule_ladder_match().await.unwrap());
    two_bots(&store).await;
    assert!(store.schedule_ladder_match().await.unwrap());
    assert!(!store.schedule_ladder_match().await.unwrap());

    let job = store.take_job().await.unwrap().unwrap();
    store.finish_job(&job, &report(0)).await.unwrap();
    let info = store.match_info(job.id).await.unwrap().unwrap();
    assert!(info.is_rated);
    assert_eq!(info.sides[0].rating_change, Some(0));
    assert!(store.schedule_ladder_match().await.unwrap());

    // After the placement games, a bot waits a while between two matches.
    run(&pool, "DELETE FROM matches WHERE status = 'queued'").await;
    run(&pool, "UPDATE bots SET games = 30").await;
    assert!(!store.schedule_ladder_match().await.unwrap());
    run(
        &pool,
        "UPDATE matches SET created_at = now() - interval '11 minutes'",
    )
    .await;
    assert!(store.schedule_ladder_match().await.unwrap());
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn match_lists_can_be_filtered_and_continued(pool: PgPool) {
    let store = Store::new(pool.clone());
    let (_, first, _) = two_bots(&store).await;
    store
        .set_built_in_bot(new_bot("hunter"), saved())
        .await
        .unwrap();
    run(
        &pool,
        "INSERT INTO matches (first_bot, second_bot, seed)
         SELECT a.id, b.id, -1 FROM bots a, bots b, generate_series(1, 20)
         WHERE a.id <> b.id ORDER BY random()",
    )
    .await;
    let page = store.matches(None, None).await.unwrap();
    assert_eq!(page.len(), 50);
    assert_eq!(page[0].seed, u64::MAX);
    assert!(page.windows(2).all(|pair| pair[0].id > pair[1].id));
    let next = store.matches(Some(page[49].id), None).await.unwrap();
    assert_eq!(next[0].id, page[49].id - 1);
    let mine = store.matches(None, Some(first)).await.unwrap();
    assert!(mine.iter().all(|m| m.sides.iter().any(|s| s.bot == first)));
}

#[sqlx::test]
#[ignore = "needs PostgreSQL"]
async fn old_replays_are_deleted_but_results_stay(pool: PgPool) {
    let store = Store::new(pool.clone());
    two_bots(&store).await;
    store.schedule_ladder_match().await.unwrap();
    let job = store.take_job().await.unwrap().unwrap();
    store.finish_job(&job, &report(1)).await.unwrap();
    assert_eq!(store.delete_old_replays(30).await.unwrap(), 0);
    run(
        &pool,
        "UPDATE replays SET created_at = now() - interval '31 days'",
    )
    .await;
    assert_eq!(store.delete_old_replays(30).await.unwrap(), 1);
    assert_eq!(store.replay(job.id).await.unwrap(), None);
    let info = store.match_info(job.id).await.unwrap().unwrap();
    assert_eq!((info.outcome, info.has_replay), (Some(1), false));
}
