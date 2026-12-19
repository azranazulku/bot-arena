//! Uploading and listing bots, and the ladder.

use arena_store::{AddBotError, Bot, MAX_NAME_LENGTH, NewBot, hash};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use rv_core::Vm;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::task::spawn_blocking;

use crate::auth::{Session, Verified};
use crate::{ApiError, AppState};

/// Largest ELF file of a bot, the same limit as in the ELF loader.
pub const MAX_PROGRAM: usize = 256 * 1024;

pub fn to_json(bot: &Bot) -> Value {
    json!({
        "id": bot.id,
        "name": bot.name,
        "owner": bot.owner,
        "rating": bot.rating,
        "games": bot.games,
        "active": bot.active,
        "createdAt": bot.created_at,
    })
}

fn list(bots: &[Bot]) -> Json<Value> {
    Json(bots.iter().map(to_json).collect())
}

pub async fn ladder(State(app): AppState) -> Result<Json<Value>, ApiError> {
    Ok(list(&app.store.ladder().await?))
}

pub async fn mine(State(app): AppState, session: Session) -> Result<Json<Value>, ApiError> {
    Ok(list(&app.store.bots_of(session.user.id).await?))
}

#[derive(Deserialize)]
pub struct Upload {
    name: String,
}

/// Takes the ELF file as the body. The router has already limited its size, and the login is
/// checked before the body is read.
pub async fn upload(
    State(app): AppState,
    Verified(session): Verified,
    Query(Upload { name }): Query<Upload>,
    program: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let invalid = |reason| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, reason);
    let name = check_name(&name)
        .map_err(|reason| invalid(reason.to_owned()))?
        .to_owned();
    let size = i32::try_from(program.len()).map_err(ApiError::internal)?;

    let sha256 = hash(&program);
    let bot = NewBot {
        name: &name,
        sha256,
        size,
    };
    // Checking the limits first avoids work for uploads that are rejected anyway. `add_bot`
    // checks them again, because other uploads can be faster.
    app.store
        .check_upload(session.user.id, &bot, &app.limits)
        .await
        .map_err(limit_error)?;
    // Loading and writing files blocks, so it does not happen in the async threads.
    let checked = program.clone();
    spawn_blocking(move || Vm::from_elf(&checked).map(drop))
        .await
        .map_err(ApiError::internal)?
        .map_err(|error| invalid(error.to_string()))?;

    // A task of its own also finishes if the client disconnects. Otherwise the file could be
    // written after the database has already forgotten the bot.
    let bot = tokio::spawn(async move {
        let bot = NewBot {
            name: &name,
            sha256,
            size,
        };
        let files = app.files.clone();
        let save = async move { spawn_blocking(move || files.save(&program).map(drop)).await? };
        app.store
            .add_bot(session.user.id, bot, &app.limits, save)
            .await
    })
    .await
    .map_err(ApiError::internal)?
    .map_err(limit_error)?;
    Ok((StatusCode::CREATED, Json(to_json(&bot))))
}

fn limit_error(error: AddBotError) -> ApiError {
    let status = match error {
        AddBotError::TooManyUploads => StatusCode::TOO_MANY_REQUESTS,
        AddBotError::TooManyActiveBots | AddBotError::NameTaken => StatusCode::CONFLICT,
        AddBotError::StorageFull => StatusCode::INSUFFICIENT_STORAGE,
        AddBotError::Database(error) => return error.into(),
    };
    ApiError::new(status, error.to_string())
}

/// Returns the name without spaces around it. Any visible text is fine, because names are
/// only ever shown as plain text.
fn check_name(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    // Invisible characters could make two names look the same or reverse the text after them.
    let is_invisible = |c: char| {
        c.is_control()
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
    };
    if name.is_empty() || name.chars().count() > MAX_NAME_LENGTH {
        Err("the name must have 1 to 40 characters")
    } else if name.contains(is_invisible) {
        Err("the name contains invisible characters")
    } else {
        Ok(name)
    }
}

pub async fn retire(
    State(app): AppState,
    Verified(session): Verified,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    if app.store.retire_bot(session.user.id, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked() {
        assert_eq!(check_name("  my bot 2 "), Ok("my bot 2"));
        assert_eq!(check_name("<b>ö</b>"), Ok("<b>ö</b>"));
        assert!(check_name(&"ö".repeat(40)).is_ok());
        for name in ["", "  ", "a\nb", "a\0", "\u{202E}abc", "a\u{200B}b"] {
            assert!(check_name(name).is_err(), "{name:?}");
        }
        assert!(check_name(&"o".repeat(41)).is_err());
    }
}
