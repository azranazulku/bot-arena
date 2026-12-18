//! Login, sessions and CSRF.

use crate::common::{Server, error_of, new_cookie};
use axum::http::Method;
use serde_json::Value;
use sqlx::PgPool;

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn login_and_logout(pool: PgPool) {
    let server = Server::start(pool.clone()).await;
    assert_eq!(server.get("/api/me").await.status(), 401);

    let browser = server.login(7).await;
    let me: Value = browser.get("/api/me").await.json().await.unwrap();
    assert_eq!(me["login"], "user7");

    // Neither the key nor anything else from GitHub is in the database.
    let key = browser.cookie.split_once('=').unwrap().1;
    let stored: String = sqlx::query_scalar(
        "SELECT coalesce((SELECT string_agg(u::text, ' ') FROM users u), '')
             || coalesce((SELECT string_agg(s::text, ' ') FROM sessions s), '')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(stored.contains("user7"));
    for secret in [key, "token-7", "not used"] {
        assert!(!stored.contains(secret), "{stored}");
    }

    let response = browser
        .change(Method::POST, "/api/auth/logout")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 204);
    assert_eq!(
        new_cookie(&response, "__Host-session").unwrap(),
        "__Host-session="
    );
    // The old cookie is useless, even if somebody kept it.
    assert_eq!(browser.get("/api/me").await.status(), 401);
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn sessions_are_separate_and_expire(pool: PgPool) {
    let server = Server::start(pool.clone()).await;
    let (first, second) = (server.login(1).await, server.login(1).await);
    let other = server.login(2).await;
    assert_ne!(first.cookie, second.cookie);
    assert_ne!(first.token, second.token);
    let response = first
        .change(Method::POST, "/api/auth/logout")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 204);
    assert_eq!(second.get("/api/me").await.status(), 200);
    assert_eq!(other.get("/api/me").await.status(), 200);

    sqlx::query("UPDATE sessions SET expires_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(second.get("/api/me").await.status(), 401);
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn forged_logins_are_rejected(pool: PgPool) {
    let server = Server::start(pool).await;
    let (cookie, asked) = server.begin_login().await;
    let (other_cookie, other) = server.begin_login().await;
    let code = format!("7:{}", asked["code_challenge"]);
    let state = asked["state"].as_str();
    assert_eq!(asked["code_challenge_method"], "S256");
    assert!(!asked.contains_key("scope"));

    for (name, cookie, query) in [
        (
            "no cookie",
            "",
            vec![("code", code.as_str()), ("state", state)],
        ),
        (
            "state of another login",
            &cookie,
            vec![("code", &code), ("state", &other["state"])],
        ),
        // PKCE: the code belongs to a login that began in another browser.
        (
            "stolen code",
            &other_cookie,
            vec![("code", &code), ("state", &other["state"])],
        ),
        ("no state", &cookie, vec![("code", &code)]),
        (
            "user refused",
            &cookie,
            vec![("error", "access_denied"), ("state", state)],
        ),
    ] {
        let response = server.return_from_github(cookie, &query).await;
        assert_eq!(response.headers()["location"], "/?login=failed", "{name}");
        assert_eq!(new_cookie(&response, "__Host-session"), None, "{name}");
    }
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn other_sites_cannot_make_changes(pool: PgPool) {
    let server = Server::start(pool).await;
    let browser = server.login(1).await;
    let other = server.login(2).await;
    let (address, token) = (server.address.as_str(), browser.token.as_str());

    // The browser sends the cookie along in all of these cases.
    for (name, origin, token) in [
        (
            "simple form of another site",
            Some("https://evil.example"),
            None,
        ),
        (
            "other site with the token",
            Some("https://evil.example"),
            Some(token),
        ),
        ("other port", Some("http://localhost:1"), Some(token)),
        ("sandboxed frame", Some("null"), Some(token)),
        ("no origin", None, Some(token)),
        ("no token", Some(address), None),
        ("empty token", Some(address), Some("")),
        ("token of another user", Some(address), Some(&other.token)),
    ] {
        let mut request = server
            .request(Method::POST, "/api/auth/logout")
            .header("cookie", &browser.cookie);
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        if let Some(token) = token {
            request = request.header("x-csrf-token", token);
        }
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), 403, "{name}");
        assert!(error_of(response).await.contains("does not come from"));
    }
    assert_eq!(browser.get("/api/me").await.status(), 200);
    // Links cannot change anything either.
    assert_eq!(browser.get("/api/auth/logout").await.status(), 405);
}

#[sqlx::test(migrations = "../arena-store/migrations")]
#[ignore = "needs PostgreSQL"]
async fn every_answer_has_security_headers(pool: PgPool) {
    let server = Server::start(pool).await;
    for (path, status) in [
        ("/", 200),
        ("/worker-TEST.js", 200),
        ("/../Cargo.toml", 404),
        ("/%2e%2e/Cargo.toml", 404),
        ("/api/health", 200),
        ("/api/nothing", 404),
    ] {
        let response = server.get(path).await;
        assert_eq!(response.status(), status, "{path}");
        let header = |name: &str| response.headers()[name].to_str().unwrap().to_owned();
        let csp = header("content-security-policy");
        assert!(
            csp.starts_with("default-src 'none'") && !csp.contains("'unsafe"),
            "{csp}"
        );
        assert_eq!(csp.contains("wasm-unsafe-eval"), path == "/worker-TEST.js");
        assert_eq!(header("x-content-type-options"), "nosniff");
        assert_eq!(
            header("cache-control") == "no-store",
            path.starts_with("/api")
        );
        // There is no CORS: other sites cannot read anything.
        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-origin")
        );
    }
}
