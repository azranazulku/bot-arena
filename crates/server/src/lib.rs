#![forbid(unsafe_code)]
//! The HTTP API: login with GitHub, bots, the ladder, matches and replays. It also delivers
//! the web app, so both have the same origin and no other site needs access.

mod auth;
mod bots;
mod built_in;
mod error;
mod github;
mod headers;
mod matches;
mod serve;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use arena_store::{BotFiles, Limits, Store};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::middleware;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tower_http::services::ServeDir;
use tower_http::timeout::TimeoutLayer;

pub use built_in::add_built_in_bots;
pub use error::ApiError;
pub use github::GitHub;
pub use serve::{ConnectionLimits, serve};

/// Largest request body, except for uploads.
const MAX_BODY: usize = 16 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

pub struct App {
    pub store: Store,
    /// Where the programs of the bots are stored.
    pub files: BotFiles,
    pub limits: Limits,
    /// `None` if no GitHub application is configured. Then nobody can log in.
    pub github: Option<GitHub>,
    /// Where browsers find this server, such as `http://localhost:8080`.
    pub origin: String,
    /// The built web app.
    pub web_dir: PathBuf,
}

type AppState = State<Arc<App>>;

/// Checks the public address of the server and removes a slash at the end.
///
/// Login cookies are only sent over HTTPS, or to the same computer. With any other address
/// nobody could log in.
pub fn parse_origin(url: &str) -> Result<String, String> {
    let origin = url.strip_suffix('/').unwrap_or(url);
    let is_local = |rest: &str| rest == "localhost" || rest.starts_with("localhost:");
    let (is_secure, host) = match origin.split_once("://") {
        Some(("https", host)) => (true, host),
        Some(("http", host)) => (is_local(host), host),
        _ => (false, ""),
    };
    if !is_secure || host.is_empty() || host.contains(['/', '?', '#', '@']) {
        return Err(format!(
            "{url:?} is neither an https address nor http://localhost, without a path"
        ));
    }
    Ok(origin.to_owned())
}

/// Reads the limit for all stored programs together, in MiB, and returns it in bytes.
pub fn parse_storage_limit(mebibytes: &str) -> Result<i64, String> {
    match mebibytes.parse::<u32>() {
        Ok(number) if number > 0 => Ok(i64::from(number) * 1024 * 1024),
        _ => Err(format!("{mebibytes:?} is not a size in MiB")),
    }
}

pub fn router(app: App) -> Router {
    let files = ServeDir::new(&app.web_dir);
    let api = Router::new()
        .route("/health", get(health))
        .route("/me", get(auth::me))
        .route("/auth/login", get(auth::login))
        .route("/auth/callback", get(auth::callback))
        .route("/auth/logout", post(auth::logout))
        .route(
            "/bots",
            get(bots::mine)
                .post(bots::upload)
                .layer(DefaultBodyLimit::max(bots::MAX_PROGRAM)),
        )
        .route("/bots/{id}", delete(bots::retire))
        .route("/ladder", get(bots::ladder))
        .route("/matches", get(matches::list).post(matches::request))
        .route("/matches/{id}", get(matches::single))
        .route("/matches/{id}/replay", get(matches::replay))
        .fallback(async || ApiError::not_found())
        .method_not_allowed_fallback(async || {
            ApiError::new(StatusCode::METHOD_NOT_ALLOWED, "method not allowed")
        })
        .layer(DefaultBodyLimit::max(MAX_BODY));
    Router::new()
        .nest("/api", api)
        .fallback_service(files)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(middleware::map_response(headers::add))
        .with_state(Arc::new(app))
}

async fn health(State(app): AppState) -> Result<Json<Value>, ApiError> {
    app.store.ping().await?;
    Ok(Json(json!({ "status": "ok" })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_limit_is_a_positive_number_of_mebibytes() {
        assert_eq!(parse_storage_limit("1"), Ok(1024 * 1024));
        assert_eq!(
            parse_storage_limit("1024"),
            Ok(Limits::default().stored_bytes)
        );
        for value in ["", "0", "-1", "1 GiB", "99999999999"] {
            assert!(parse_storage_limit(value).is_err(), "{value:?}");
        }
    }

    #[test]
    fn only_addresses_with_working_cookies_are_accepted() {
        for (url, origin) in [
            ("http://localhost:8080", "http://localhost:8080"),
            ("http://localhost:8080/", "http://localhost:8080"),
            ("https://arena.example", "https://arena.example"),
        ] {
            assert_eq!(parse_origin(url).as_deref(), Ok(origin));
        }
        for url in [
            "",
            "localhost:8080",
            "http://arena.example",
            "http://localhost.example",
            "http://localhost@arena.example",
            "https://",
            "https://arena.example/path",
        ] {
            assert!(parse_origin(url).is_err(), "{url}");
        }
    }
}
