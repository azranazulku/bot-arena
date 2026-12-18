//! Login, sessions and protection against cross-site request forgery.
//!
//! The browser keeps a random session key in a cookie that scripts cannot read. The database
//! only has its hash. Requests that change something also need the `Origin` of this server
//! and a token that another site cannot know, because it can only be read from `/api/me`.

use std::sync::Arc;

use arena_store::{Sha256Hash, User, hash};
use axum::Json;
use axum::extract::{FromRequestParts, Query, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Redirect};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ApiError, App, AppState};

// Browsers accept the prefix `__Host-` only for cookies that are sent over HTTPS (or to
// localhost) and belong to exactly this host, so no other site can set them.
const SESSION_COOKIE: &str = "__Host-session";
const LOGIN_COOKIE: &str = "__Host-login";

const SESSION_SECONDS: i32 = 7 * 24 * 60 * 60;
const LOGIN_SECONDS: i32 = 10 * 60;

/// A logged-in user. Handlers that take one can only be used with a session.
pub struct Session {
    pub user: User,
    key: String,
}

/// A logged-in user whose request comes from our own page. Every handler that changes
/// something takes this instead of [`Session`].
pub struct Verified(pub Session);

impl Session {
    /// The token that must accompany requests that change something.
    fn csrf_token(&self) -> String {
        hex(&hash(format!("csrf:{}", self.key).as_bytes()))
    }
}

impl FromRequestParts<Arc<App>> for Session {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, ApiError> {
        let unauthorized = || ApiError::new(StatusCode::UNAUTHORIZED, "please log in");
        let key = cookie(&parts.headers, SESSION_COOKIE).ok_or_else(unauthorized)?;
        let user = app.store.session_user(&hash(key.as_bytes())).await?;
        Ok(Self {
            user: user.ok_or_else(unauthorized)?,
            key: key.to_owned(),
        })
    }
}

impl FromRequestParts<Arc<App>> for Verified {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, ApiError> {
        let session = Session::from_request_parts(parts, app).await?;
        let origin = parts.headers.get(header::ORIGIN);
        let token = parts.headers.get("x-csrf-token");
        let is_ours = origin.is_some_and(|origin| origin.as_bytes() == app.origin.as_bytes());
        let is_valid =
            token.is_some_and(|token| is_equal(token.as_bytes(), session.csrf_token().as_bytes()));
        if is_ours && is_valid {
            Ok(Self(session))
        } else {
            Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "this request does not come from the Bot Arena page",
            ))
        }
    }
}

pub async fn me(session: Session) -> Json<Value> {
    Json(json!({ "login": session.user.login, "csrfToken": session.csrf_token() }))
}

/// Sends the user to GitHub. What must match when they return is kept in a cookie.
pub async fn login(State(app): AppState) -> Result<impl IntoResponse, ApiError> {
    let github = app.github.as_ref().ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "login is not configured on this server",
        )
    })?;
    let (state, verifier) = (random_key()?, random_key()?);
    let url = github
        .login_url(&redirect_address(&app), &state, &verifier)
        .map_err(ApiError::internal)?;
    let cookie = set_cookie(LOGIN_COOKIE, &format!("{state}.{verifier}"), LOGIN_SECONDS);
    Ok((
        AppendHeaders([(header::SET_COOKIE, cookie)]),
        Redirect::to(url.as_str()),
    ))
}

#[derive(Deserialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
}

/// The user returns from GitHub.
pub async fn callback(
    State(app): AppState,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Result<impl IntoResponse, ApiError> {
    let mut cookies = vec![(header::SET_COOKIE, set_cookie(LOGIN_COOKIE, "", 0))];
    let page = match finish_login(&app, &headers, query).await? {
        Some(key) => {
            cookies.push((
                header::SET_COOKIE,
                set_cookie(SESSION_COOKIE, &key, SESSION_SECONDS),
            ));
            "/"
        }
        None => "/?login=failed",
    };
    Ok((AppendHeaders(cookies), Redirect::to(page)))
}

/// Returns the key of a new session, or `None` if the login is not valid.
async fn finish_login(
    app: &App,
    headers: &HeaderMap,
    query: Callback,
) -> Result<Option<String>, ApiError> {
    let expected = cookie(headers, LOGIN_COOKIE).and_then(|value| value.split_once('.'));
    let (Some(github), Some((state, verifier)), Some(code), Some(returned)) =
        (&app.github, expected, query.code, query.state)
    else {
        return Ok(None);
    };
    // Otherwise another site could log the user into the attacker's account.
    if !is_equal(state.as_bytes(), returned.as_bytes()) {
        return Ok(None);
    }
    let account = match github
        .account(&code, verifier, &redirect_address(app))
        .await
    {
        Ok(account) => account,
        Err(error) => {
            tracing::warn!("{error}");
            return Ok(None);
        }
    };
    let user = app.store.sign_in(account.id, &account.login).await?;
    if let Some(old) = cookie(headers, SESSION_COOKIE) {
        app.store.delete_session(&hash(old.as_bytes())).await?;
    }
    let key = random_key()?;
    app.store
        .create_session(user.id, &hash(key.as_bytes()), SESSION_SECONDS)
        .await?;
    Ok(Some(key))
}

pub async fn logout(
    State(app): AppState,
    Verified(session): Verified,
) -> Result<impl IntoResponse, ApiError> {
    app.store
        .delete_session(&hash(session.key.as_bytes()))
        .await?;
    Ok((
        StatusCode::NO_CONTENT,
        AppendHeaders([(header::SET_COOKIE, set_cookie(SESSION_COOKIE, "", 0))]),
    ))
}

fn redirect_address(app: &App) -> String {
    format!("{}/api/auth/callback", app.origin)
}

/// `SameSite=Lax` is the strictest value that still works when GitHub sends the user back.
fn set_cookie(name: &str, value: &str, seconds: i32) -> String {
    format!("{name}={value}; Path=/; Max-Age={seconds}; HttpOnly; Secure; SameSite=Lax")
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(found, value)| (found == name).then_some(value))
}

/// Returns 256 random bits as text.
fn random_key() -> Result<String, ApiError> {
    let mut bytes = Sha256Hash::default();
    getrandom::fill(&mut bytes).map_err(ApiError::internal)?;
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Compares hashes, so the time it takes says nothing about where the values differ.
fn is_equal(a: &[u8], b: &[u8]) -> bool {
    hash(a) == hash(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_are_found_by_their_exact_name() {
        let mut headers = HeaderMap::new();
        headers.append(header::COOKIE, "a=1; __Host-session=key".parse().unwrap());
        headers.append(header::COOKIE, "x__Host-login=no; b".parse().unwrap());
        assert_eq!(cookie(&headers, SESSION_COOKIE), Some("key"));
        assert_eq!(cookie(&headers, LOGIN_COOKIE), None);
    }

    #[test]
    fn keys_are_long_and_different() {
        let (a, b) = (random_key().unwrap(), random_key().unwrap());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }
}
