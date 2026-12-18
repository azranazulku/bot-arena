#![forbid(unsafe_code)]
//! Everything the server and the worker store: users, sessions, bots, the match queue and
//! ratings in PostgreSQL, and the bots' programs on disk.

mod bots;
pub mod elo;
mod files;
mod matches;
pub mod pairing;
mod users;

pub use bots::{AddBotError, Bot, MAX_NAME_LENGTH, NewBot};
pub use files::{BotFiles, Sha256Hash, hash};
pub use matches::{Job, MatchInfo, MatchReport, RequestMatchError, Side};
pub use sqlx::Error;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
pub use users::User;

/// What a single user may do, and how long the queue may become.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub active_bots: i64,
    pub uploads_per_hour: i64,
    pub requests_per_hour: i64,
    /// Requested matches are rejected while this many matches are waiting.
    pub queue_length: i64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            active_bots: 3,
            uploads_per_hour: 10,
            requests_per_hour: 20,
            queue_length: 200,
        }
    }
}

/// The database. Cloning it is cheap.
#[derive(Debug, Clone)]
pub struct Store {
    pool: PgPool,
}

impl Store {
    pub async fn connect(url: &str) -> Result<Self, Error> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(url)
            .await?;
        Ok(Self { pool })
    }

    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Brings the tables up to date.
    pub async fn migrate(&self) -> Result<(), sqlx::migrate::MigrateError> {
        sqlx::migrate!().run(&self.pool).await
    }

    /// Checks that the database answers.
    pub async fn ping(&self) -> Result<(), Error> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }
}
