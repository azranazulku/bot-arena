//! Lists of matches, single matches, replays and requested matches.

use arena_store::{MatchInfo, RequestMatchError, Side};
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::Verified;
use crate::{ApiError, AppState};

fn to_json(info: &MatchInfo) -> Value {
    let side = |side: &Side| {
        json!({
            "bot": side.bot,
            "name": side.name,
            "owner": side.owner,
            "health": side.health,
            "crash": side.crash,
            "ratingChange": side.rating_change,
        })
    };
    json!({
        "id": info.id,
        // JavaScript numbers cannot hold every seed.
        "seed": info.seed.to_string(),
        "status": info.status,
        "rated": info.is_rated,
        "createdAt": info.created_at,
        "outcome": info.outcome,
        "turns": info.turns,
        "hasReplay": info.has_replay,
        "sides": info.sides.each_ref().map(side),
    })
}

#[derive(Deserialize)]
pub struct Filter {
    /// Only matches older than this one.
    before: Option<i64>,
    /// Only matches of this bot.
    bot: Option<i64>,
}

pub async fn list(
    State(app): AppState,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>, ApiError> {
    let matches = app.store.matches(filter.before, filter.bot).await?;
    Ok(Json(matches.iter().map(to_json).collect()))
}

pub async fn single(State(app): AppState, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    let info = app.store.match_info(id).await?;
    Ok(Json(to_json(&info.ok_or_else(ApiError::not_found)?)))
}

pub async fn replay(
    State(app): AppState,
    Path(id): Path<i64>,
) -> Result<impl IntoResponse, ApiError> {
    let data = app.store.replay(id).await?;
    let name = format!("attachment; filename=\"match-{id}.replay\"");
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
            (header::CONTENT_DISPOSITION, name),
        ],
        data.ok_or_else(ApiError::not_found)?,
    ))
}

#[derive(Deserialize)]
pub struct Challenge {
    bot: i64,
    opponent: i64,
}

/// Queues an unrated match between a bot of the user and any other bot.
pub async fn request(
    State(app): AppState,
    Verified(session): Verified,
    Json(challenge): Json<Challenge>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let id = app
        .store
        .request_match(
            session.user.id,
            challenge.bot,
            challenge.opponent,
            &app.limits,
        )
        .await
        .map_err(|error| {
            let status = match error {
                RequestMatchError::NotYourBot => StatusCode::FORBIDDEN,
                RequestMatchError::NoSuchOpponent => StatusCode::NOT_FOUND,
                RequestMatchError::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
                RequestMatchError::QueueFull => StatusCode::SERVICE_UNAVAILABLE,
                RequestMatchError::Database(error) => return error.into(),
            };
            ApiError::new(status, error.to_string())
        })?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}
