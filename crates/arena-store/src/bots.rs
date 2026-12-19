use std::collections::HashSet;
use std::time::Duration;
use std::{fmt, io};

use sqlx::{FromRow, PgConnection};

use crate::{BotFiles, Error, Limits, Sha256Hash, Store};

/// Longest name of a bot in characters.
pub const MAX_NAME_LENGTH: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Bot {
    pub id: i64,
    /// Chosen by the user: only ever show it as plain text.
    pub name: String,
    /// The owner's name on GitHub, or `None` for a built-in bot.
    pub owner: Option<String>,
    pub rating: i32,
    /// Rated matches played.
    pub games: i32,
    /// Whether the bot takes part in the ladder.
    pub active: bool,
    /// Seconds since 1970.
    pub created_at: i64,
}

/// A bot whose program has been checked.
#[derive(Debug, Clone, Copy)]
pub struct NewBot<'a> {
    pub name: &'a str,
    pub sha256: Sha256Hash,
    pub size: i32,
}

#[derive(Debug)]
pub enum AddBotError {
    TooManyActiveBots,
    TooManyUploads,
    /// The user has another active bot with this name.
    NameTaken,
    /// The programs of all users together have reached their limit.
    StorageFull,
    Database(Error),
}

impl fmt::Display for AddBotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyActiveBots => f.write_str("too many active bots; retire one first"),
            Self::TooManyUploads => f.write_str("too many uploads in the last hour"),
            Self::NameTaken => f.write_str("you already have an active bot with this name"),
            Self::StorageFull => f.write_str("the server has no space for more programs"),
            Self::Database(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for AddBotError {}

impl From<Error> for AddBotError {
    fn from(error: Error) -> Self {
        match error.as_database_error() {
            Some(database) if database.is_unique_violation() => Self::NameTaken,
            _ => Self::Database(error),
        }
    }
}

macro_rules! select_bots {
    ($rest:literal) => {
        concat!(
            "SELECT bots.id, name, users.login AS owner, rating, games, active,
                    extract(epoch FROM bots.created_at)::bigint AS created_at
             FROM bots LEFT JOIN users ON users.id = user_id ",
            $rest
        )
    };
}

/// Fails if the user cannot add another bot now.
async fn check_limits(
    connection: &mut PgConnection,
    user: i64,
    limits: &Limits,
) -> Result<(), AddBotError> {
    let (active, recent): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE active),
                count(*) FILTER (WHERE created_at > now() - interval '1 hour')
         FROM bots WHERE user_id = $1",
    )
    .bind(user)
    .fetch_one(connection)
    .await?;
    if recent >= limits.uploads_per_hour {
        Err(AddBotError::TooManyUploads)
    } else if active >= limits.active_bots {
        Err(AddBotError::TooManyActiveBots)
    } else {
        Ok(())
    }
}

/// Fails if the bot's program is new and does not fit into the storage any more.
async fn check_storage(
    connection: &mut PgConnection,
    bot: &NewBot<'_>,
    limits: &Limits,
) -> Result<(), AddBotError> {
    let (stored, is_stored): (i64, bool) = sqlx::query_as(
        "SELECT coalesce(sum(size), 0), coalesce(bool_or(sha256 = $1), false)
         FROM (SELECT DISTINCT ON (sha256) sha256, size FROM bots) AS programs",
    )
    .bind(bot.sha256.as_slice())
    .fetch_one(connection)
    .await?;
    if is_stored || stored.saturating_add(bot.size.into()) <= limits.stored_bytes {
        Ok(())
    } else {
        Err(AddBotError::StorageFull)
    }
}

/// Waits until no other transaction adds bots or removes files, until this one ends. Without
/// it, a file could be removed just before a bot that needs it is added.
async fn lock_files(connection: &mut PgConnection) -> Result<(), Error> {
    // Any number works, as long as nothing else uses the same one.
    sqlx::query("SELECT pg_advisory_xact_lock(7236001)")
        .execute(connection)
        .await?;
    Ok(())
}

impl Store {
    /// Tells early whether [`Store::add_bot`] would reject the bot because of a limit.
    pub async fn check_upload(
        &self,
        user: i64,
        bot: &NewBot<'_>,
        limits: &Limits,
    ) -> Result<(), AddBotError> {
        let mut connection = self.pool.acquire().await?;
        check_limits(&mut connection, user, limits).await?;
        check_storage(&mut connection, bot, limits).await
    }

    /// Adds a bot to the ladder, if the user's limits allow it.
    ///
    /// `save` stores the program. It only runs once nothing else can reject the bot, so
    /// rejected uploads leave no files behind. If it fails, the bot is not added.
    pub async fn add_bot(
        &self,
        user: i64,
        bot: NewBot<'_>,
        limits: &Limits,
        save: impl Future<Output = io::Result<()>>,
    ) -> Result<Bot, AddBotError> {
        let mut transaction = self.pool.begin().await?;
        // Locking the user makes simultaneous uploads wait, so they cannot pass the limits.
        sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE")
            .bind(user)
            .fetch_one(&mut *transaction)
            .await?;
        check_limits(&mut transaction, user, limits).await?;
        lock_files(&mut transaction).await?;
        // The lock also keeps uploads of different users from passing this limit together.
        check_storage(&mut transaction, &bot, limits).await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO bots (user_id, name, sha256, size) VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(user)
        .bind(bot.name)
        .bind(bot.sha256.as_slice())
        .bind(bot.size)
        .fetch_one(&mut *transaction)
        .await?;
        let bot = sqlx::query_as(select_bots!("WHERE bots.id = $1"))
            .bind(id)
            .fetch_one(&mut *transaction)
            .await?;
        save.await.map_err(Error::from)?;
        transaction.commit().await?;
        Ok(bot)
    }

    /// Makes sure that a built-in bot takes part in its current version. `save` stores its
    /// program.
    pub async fn set_built_in_bot(
        &self,
        bot: NewBot<'_>,
        save: impl Future<Output = io::Result<()>>,
    ) -> Result<(), Error> {
        let mut transaction = self.pool.begin().await?;
        lock_files(&mut transaction).await?;
        sqlx::query(
            "UPDATE bots SET active = false
             WHERE user_id IS NULL AND active AND name = $1 AND sha256 <> $2",
        )
        .bind(bot.name)
        .bind(bot.sha256.as_slice())
        .execute(&mut *transaction)
        .await?;
        sqlx::query(
            "INSERT INTO bots (name, sha256, size) VALUES ($1, $2, $3)
             ON CONFLICT (user_id, name) WHERE active DO NOTHING",
        )
        .bind(bot.name)
        .bind(bot.sha256.as_slice())
        .bind(bot.size)
        .execute(&mut *transaction)
        .await?;
        save.await?;
        transaction.commit().await
    }

    /// Removes files that no bot uses and that are older than `min_age`, and returns how many
    /// there were. They remain if the server stops while it stores a bot.
    ///
    /// This blocks while it reads the directory, so it is meant for the start of the server.
    pub async fn remove_unused_files(
        &self,
        files: &BotFiles,
        min_age: Duration,
    ) -> Result<usize, Error> {
        let mut transaction = self.pool.begin().await?;
        lock_files(&mut transaction).await?;
        // Retired bots keep their files, because matches may still be waiting for them.
        let used: HashSet<Vec<u8>> = sqlx::query_scalar("SELECT DISTINCT sha256 FROM bots")
            .fetch_all(&mut *transaction)
            .await?
            .into_iter()
            .collect();
        let removed = files.remove_unused(|hash| used.contains(hash.as_slice()), min_age)?;
        transaction.commit().await?;
        Ok(removed)
    }

    /// Takes a bot of this user out of the ladder. Returns whether there was one to retire.
    pub async fn retire_bot(&self, user: i64, bot: i64) -> Result<bool, Error> {
        let result =
            sqlx::query("UPDATE bots SET active = false WHERE id = $1 AND user_id = $2 AND active")
                .bind(bot)
                .bind(user)
                .execute(&self.pool)
                .await?;
        Ok(result.rows_affected() == 1)
    }

    /// Returns the latest bots of a user, including retired ones.
    pub async fn bots_of(&self, user: i64) -> Result<Vec<Bot>, Error> {
        sqlx::query_as(select_bots!(
            "WHERE user_id = $1 ORDER BY active DESC, bots.id DESC LIMIT 100"
        ))
        .bind(user)
        .fetch_all(&self.pool)
        .await
    }

    /// Returns the active bots with the highest ratings.
    pub async fn ladder(&self) -> Result<Vec<Bot>, Error> {
        sqlx::query_as(select_bots!(
            "WHERE active ORDER BY rating DESC, bots.id LIMIT 100"
        ))
        .fetch_all(&self.pool)
        .await
    }
}
