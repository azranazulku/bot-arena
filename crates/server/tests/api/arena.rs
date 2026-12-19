//! Bots, the ladder, matches and replays.

use std::fs;
use std::path::Path;

use arena_store::{Limits, MatchReport, hash};
use axum::http::Method;
use reqwest::Response;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::common::{Browser, LIMITS, Server, error_of};

fn program(name: &str) -> Vec<u8> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    fs::read(format!("{root}/bots/build/{name}.elf"))
        .unwrap_or_else(|error| panic!("cannot read bot {name} ({error}); run `make -C bots`"))
}

async fn upload(browser: &Browser<'_>, name: &str, program: Vec<u8>) -> Response {
    let request = browser
        .change(Method::POST, "/api/bots")
        .query(&[("name", name)]);
    request.body(program).send().await.unwrap()
}

/// Uploads a bot that must be accepted, and returns its id.
async fn add(browser: &Browser<'_>, name: &str) -> i64 {
    let response = upload(browser, name, program("hunter")).await;
    assert_eq!(response.status(), 201);
    json(response).await["id"].as_i64().unwrap()
}

async fn json(response: Response) -> Value {
    assert!(response.status().is_success(), "{}", response.status());
    response.json().await.unwrap()
}

async fn challenge(browser: &Browser<'_>, bot: i64, opponent: i64) -> Response {
    let request = browser.change(Method::POST, "/api/matches");
    let body = json!({ "bot": bot, "opponent": opponent });
    request.json(&body).send().await.unwrap()
}

fn stored_files(server: &Server) -> usize {
    fs::read_dir(&server.bots_dir).unwrap().count()
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn uploaded_bot_joins_the_ladder(pool: PgPool) {
    let server = Server::start(pool).await;
    let (browser, other) = (server.login(1).await, server.login(2).await);
    let name = "<img src=x> ö";
    let response = upload(&browser, name, program("hunter")).await;
    assert_eq!(response.status(), 201);
    let bot = json(response).await;
    assert_eq!(bot["name"], name);
    assert_eq!(
        (&bot["owner"], &bot["rating"]),
        (&json!("user1"), &json!(1200))
    );

    assert_eq!(json(browser.get("/api/bots").await).await, json!([bot]));
    assert_eq!(json(other.get("/api/bots").await).await, json!([]));
    assert_eq!(json(server.get("/api/ladder").await).await, json!([bot]));

    // The same program is stored once, under a name that the user has no influence on.
    add(&other, "copy").await;
    assert_eq!(stored_files(&server), 1);
    let file = fs::read_dir(&server.bots_dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let expected: String = hash(&program("hunter"))
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(file.file_name().to_str(), Some(expected.as_str()));
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn invalid_uploads_leave_nothing_behind(pool: PgPool) {
    let server = Server::start(pool).await;
    let browser = server.login(1).await;
    let mut truncated = program("hunter");
    truncated.truncate(1000);
    let mut other_machine = program("hunter");
    other_machine[18] = 0x3E; // x86-64
    for (name, program, status, reason) in [
        ("bot", b"#!/bin/sh".to_vec(), 422, "not an ELF file"),
        ("bot", truncated, 422, "truncated"),
        ("bot", other_machine, 422, "not built for RISC-V"),
        ("bot", Vec::new(), 422, "truncated"),
        ("", program("hunter"), 422, "name"),
        ("a\u{202E}b", program("hunter"), 422, "invisible"),
    ] {
        let response = upload(&browser, name, program).await;
        assert_eq!(response.status(), status, "{reason}");
        let error = error_of(response).await;
        assert!(error.contains(reason), "{error}");
    }
    let response = upload(&browser, "bot", vec![0; 256 * 1024 + 1]).await;
    assert_eq!(response.status(), 413);
    assert_eq!(stored_files(&server), 0);
    assert_eq!(json(server.get("/api/ladder").await).await, json!([]));
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn changes_need_a_login_and_our_own_page(pool: PgPool) {
    let server = Server::start(pool).await;
    let browser = server.login(1).await;
    let bot = add(&browser, "bot").await;
    for (method, path) in [
        (Method::POST, "/api/bots?name=x".to_owned()),
        (Method::DELETE, format!("/api/bots/{bot}")),
        (Method::POST, "/api/matches".to_owned()),
        (Method::POST, "/api/auth/logout".to_owned()),
    ] {
        let response = server.request(method.clone(), &path).send().await.unwrap();
        assert_eq!(response.status(), 401, "{method} {path}");
        let forged = server
            .request(method.clone(), &path)
            .header("cookie", &browser.cookie)
            .header("origin", "https://evil.example");
        assert_eq!(
            forged.send().await.unwrap().status(),
            403,
            "{method} {path}"
        );
    }
    assert_eq!(server.get("/api/bots").await.status(), 401);
    assert_eq!(
        json(browser.get("/api/bots").await).await[0]["active"],
        true
    );
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn only_owners_can_retire_bots_and_limits_apply(pool: PgPool) {
    let server = Server::start(pool).await;
    let (browser, other) = (server.login(1).await, server.login(2).await);
    let first = add(&browser, "a").await;
    let retire = async |browser: &Browser<'_>| {
        let request = browser.change(Method::DELETE, &format!("/api/bots/{first}"));
        request.send().await.unwrap().status()
    };

    let response = upload(&browser, "a", program("spinner")).await;
    assert_eq!(response.status(), 409);
    assert!(error_of(response).await.contains("with this name"));
    // The program of the rejected bot was not stored.
    assert_eq!(stored_files(&server), 1);
    add(&browser, "b").await;
    let response = upload(&browser, "c", program("sniper")).await;
    assert_eq!(response.status(), 409);
    assert!(error_of(response).await.contains("too many active bots"));
    assert_eq!(stored_files(&server), 1);

    assert_eq!(retire(&other).await, 404);
    assert_eq!(retire(&browser).await, 204);
    add(&browser, "c").await;
    assert_eq!(
        json(server.get("/api/ladder").await)
            .await
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let response = upload(&browser, "d", program("hunter")).await;
    assert_eq!(response.status(), 429);
    assert_eq!(LIMITS.uploads_per_hour, 3);
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn full_storage_takes_only_known_programs(pool: PgPool) {
    let limits = Limits {
        stored_bytes: program("hunter").len() as i64,
        ..LIMITS
    };
    let server = Server::start_with(pool, limits).await;
    let (browser, other) = (server.login(1).await, server.login(2).await);
    add(&browser, "a").await;
    let response = upload(&other, "b", program("spinner")).await;
    assert_eq!(response.status(), 507);
    assert!(error_of(response).await.contains("no space"));
    assert_eq!(stored_files(&server), 1);
    // This program is stored already, so it needs no more space.
    add(&other, "b").await;
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn matches_can_be_requested_and_watched(pool: PgPool) {
    let server = Server::start(pool).await;
    let (browser, other) = (server.login(1).await, server.login(2).await);
    let (mine, theirs) = (add(&browser, "mine").await, add(&other, "theirs").await);

    assert_eq!(challenge(&browser, theirs, mine).await.status(), 403);
    assert_eq!(challenge(&browser, mine, 999).await.status(), 404);
    let response = challenge(&browser, mine, theirs).await;
    assert_eq!(response.status(), 201);
    let id = json(response).await["id"].as_i64().unwrap();

    let path = format!("/api/matches/{id}");
    let queued = json(server.get(&path).await).await;
    assert_eq!(
        (&queued["status"], &queued["rated"]),
        (&json!("queued"), &json!(false))
    );
    assert_eq!(server.get(&format!("{path}/replay")).await.status(), 404);

    let job = server.store.take_job().await.unwrap().unwrap();
    let report = MatchReport {
        outcome: 1,
        turns: 10,
        health: [3, 0],
        crashes: [None, None],
        replay: b"the replay",
    };
    assert!(server.store.finish_job(&job, &report).await.unwrap());

    let finished = json(server.get(&path).await).await;
    assert_eq!(
        (&finished["status"], &finished["outcome"]),
        (&json!("finished"), &json!(1))
    );
    assert_eq!(finished["seed"], job.seed.to_string());
    assert_eq!(finished["sides"][0]["name"], "mine");
    assert_eq!(finished["sides"][1]["owner"], "user2");
    let list = json(server.get(&format!("/api/matches?bot={mine}")).await).await;
    assert_eq!(list, json!([finished]));
    let older = json(server.get(&format!("/api/matches?before={id}")).await).await;
    assert_eq!(older, json!([]));

    let replay = server.get(&format!("{path}/replay")).await;
    assert_eq!(replay.headers()["content-type"], "application/octet-stream");
    let disposition = replay.headers()["content-disposition"]
        .to_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        disposition,
        format!("attachment; filename=\"match-{id}.replay\"")
    );
    assert_eq!(replay.bytes().await.unwrap().as_ref(), b"the replay");

    assert_eq!(challenge(&browser, mine, theirs).await.status(), 201);
    assert_eq!(challenge(&browser, mine, theirs).await.status(), 429);
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn nonsense_is_a_client_error(pool: PgPool) {
    let server = Server::start(pool).await;
    let browser = server.login(1).await;
    for path in [
        "/api/matches/abc",
        "/api/matches/99999999999999999999",
        "/api/matches?before=x",
        "/api/matches/0",
        "/api/matches/-1/replay",
    ] {
        let status = server.get(path).await.status();
        assert!(status.is_client_error(), "{path}: {status}");
    }
    for body in ["", "{", "[]", r#"{"bot":1}"#, r#"{"bot":"1","opponent":2}"#] {
        let request = browser.change(Method::POST, "/api/matches");
        let request = request
            .header("content-type", "application/json")
            .body(body);
        let status = request.send().await.unwrap().status();
        assert!(status.is_client_error(), "{body}: {status}");
    }
    let large = browser
        .change(Method::POST, "/api/matches")
        .json(&"x".repeat(20_000));
    assert_eq!(large.send().await.unwrap().status(), 413);
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn built_in_bots_are_added_once(pool: PgPool) {
    let server = Server::start(pool).await;
    let files = arena_store::BotFiles::new(&server.bots_dir);
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../bots/build"));
    for _ in 0..2 {
        server::add_built_in_bots(&server.store, &files, dir)
            .await
            .unwrap();
        let ladder = json(server.get("/api/ladder").await).await;
        let names: Vec<_> = ladder
            .as_array()
            .unwrap()
            .iter()
            .map(|bot| &bot["name"])
            .collect();
        assert_eq!(names.len(), 4, "{names:?}");
        assert!(
            ladder
                .as_array()
                .unwrap()
                .iter()
                .all(|bot| bot["owner"].is_null())
        );
    }
}
