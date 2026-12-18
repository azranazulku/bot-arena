use std::fmt;

use sqlx::{FromRow, Row};

use crate::elo::{self, Score};
use crate::files::random_u64;
use crate::pairing::{self, Candidate};
use crate::{Error, Limits, Sha256Hash, Store};

/// How long a worker may take to report the result of a match.
const LEASE_SECONDS: f64 = 60.0;
/// How often a match is tried before it is given up.
const MAX_ATTEMPTS: i32 = 3;
/// Ladder matches a new bot plays as fast as possible.
const PLACEMENT_GAMES: i64 = 30;
/// Minutes between ladder matches of a bot after that.
const MINUTES_BETWEEN_GAMES: i32 = 10;
/// Keeps two workers from scheduling the same match. Any constant will do.
const SCHEDULE_LOCK: i64 = 0x0061_7265_6E61;

/// A match that a worker has to play now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub id: i64,
    /// Tells apart workers that were given the same match one after the other.
    attempt: i32,
    pub seed: u64,
    /// The programs of both bots.
    pub bots: [Sha256Hash; 2],
}

/// What happened in a match.
#[derive(Debug, Clone)]
pub struct MatchReport<'a> {
    /// 0 for a draw, otherwise 1 or 2 for the winner.
    pub outcome: i16,
    pub turns: i32,
    pub health: [i16; 2],
    pub crashes: [Option<String>; 2],
    pub replay: &'a [u8],
}

/// One player of a match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Side {
    pub bot: i64,
    pub name: String,
    /// The owner's name on GitHub, or `None` for a built-in bot.
    pub owner: Option<String>,
    pub health: Option<i16>,
    pub crash: Option<String>,
    /// How the rating changed, if the match was rated.
    pub rating_change: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchInfo {
    pub id: i64,
    pub seed: u64,
    /// `queued`, `running`, `finished` or `failed`.
    pub status: String,
    pub is_rated: bool,
    /// Seconds since 1970.
    pub created_at: i64,
    pub outcome: Option<i16>,
    pub turns: Option<i32>,
    pub has_replay: bool,
    pub sides: [Side; 2],
}

impl FromRow<'_, sqlx::postgres::PgRow> for MatchInfo {
    fn from_row(row: &sqlx::postgres::PgRow) -> Result<Self, Error> {
        let side = |player: &str| {
            let column = |name: &str| format!("{player}_{name}");
            Ok::<_, Error>(Side {
                bot: row.try_get(column("bot").as_str())?,
                name: row.try_get(column("name").as_str())?,
                owner: row.try_get(column("owner").as_str())?,
                health: row.try_get(column("health").as_str())?,
                crash: row.try_get(column("crash").as_str())?,
                rating_change: row.try_get(column("change").as_str())?,
            })
        };
        Ok(Self {
            id: row.try_get("id")?,
            seed: row.try_get::<i64, _>("seed")?.cast_unsigned(),
            status: row.try_get("status")?,
            is_rated: row.try_get("is_rated")?,
            created_at: row.try_get("created_at")?,
            outcome: row.try_get("outcome")?,
            turns: row.try_get("turns")?,
            has_replay: row.try_get("has_replay")?,
            sides: [side("first")?, side("second")?],
        })
    }
}

macro_rules! select_matches {
    ($rest:literal) => {
        concat!(
            "SELECT matches.id, seed, status, requested_by IS NULL AS is_rated, outcome, turns,
                    extract(epoch FROM matches.created_at)::bigint AS created_at,
                    EXISTS (SELECT 1 FROM replays WHERE match_id = matches.id) AS has_replay,
                    first_bot, a.name AS first_name, ua.login AS first_owner,
                    first_health, first_crash, first_change,
                    second_bot, b.name AS second_name, ub.login AS second_owner,
                    second_health, second_crash, second_change
             FROM matches
             JOIN bots a ON a.id = first_bot LEFT JOIN users ua ON ua.id = a.user_id
             JOIN bots b ON b.id = second_bot LEFT JOIN users ub ON ub.id = b.user_id ",
            $rest
        )
    };
}

#[derive(Debug)]
pub enum RequestMatchError {
    /// The user can only send their own active bots into a match.
    NotYourBot,
    /// The opponent does not exist, is retired, or is the same bot.
    NoSuchOpponent,
    TooManyRequests,
    QueueFull,
    Database(Error),
}

impl fmt::Display for RequestMatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotYourBot => f.write_str("this is not one of your active bots"),
            Self::NoSuchOpponent => f.write_str("this opponent is not available"),
            Self::TooManyRequests => f.write_str("too many requested matches in the last hour"),
            Self::QueueFull => f.write_str("too many matches are waiting; try again later"),
            Self::Database(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RequestMatchError {}

impl From<Error> for RequestMatchError {
    fn from(error: Error) -> Self {
        Self::Database(error)
    }
}

fn new_seed() -> Result<i64, Error> {
    Ok(random_u64()?.cast_signed())
}

impl Store {
    /// Queues an unrated match and returns its id.
    pub async fn request_match(
        &self,
        user: i64,
        bot: i64,
        opponent: i64,
        limits: &Limits,
    ) -> Result<i64, RequestMatchError> {
        let mut transaction = self.pool.begin().await?;
        // Locking the user makes simultaneous requests wait, so they cannot pass the limit.
        sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE")
            .bind(user)
            .fetch_one(&mut *transaction)
            .await?;
        let is_own: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM bots WHERE id = $1 AND user_id = $2 AND active)",
        )
        .bind(bot)
        .bind(user)
        .fetch_one(&mut *transaction)
        .await?;
        if !is_own {
            return Err(RequestMatchError::NotYourBot);
        }
        let has_opponent: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM bots WHERE id = $1 AND id <> $2 AND active)",
        )
        .bind(opponent)
        .bind(bot)
        .fetch_one(&mut *transaction)
        .await?;
        if !has_opponent {
            return Err(RequestMatchError::NoSuchOpponent);
        }
        let recent: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM matches
             WHERE requested_by = $1 AND created_at > now() - interval '1 hour'",
        )
        .bind(user)
        .fetch_one(&mut *transaction)
        .await?;
        if recent >= limits.requests_per_hour {
            return Err(RequestMatchError::TooManyRequests);
        }
        // Different users may pass this check at the same time. Each of them can add one
        // match too many at most, which does no harm.
        let waiting: i64 =
            sqlx::query_scalar("SELECT count(*) FROM matches WHERE status = 'queued'")
                .fetch_one(&mut *transaction)
                .await?;
        if waiting >= limits.queue_length {
            return Err(RequestMatchError::QueueFull);
        }
        let id = sqlx::query_scalar(
            "INSERT INTO matches (first_bot, second_bot, seed, requested_by)
             VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(bot)
        .bind(opponent)
        .bind(new_seed()?)
        .bind(user)
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(id)
    }

    /// Queues a rated match if one is due and none is waiting. Returns whether it did.
    pub async fn schedule_ladder_match(&self) -> Result<bool, Error> {
        let mut transaction = self.pool.begin().await?;
        let is_first: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1)")
            .bind(SCHEDULE_LOCK)
            .fetch_one(&mut *transaction)
            .await?;
        if !is_first {
            return Ok(false);
        }
        let is_waiting: bool = sqlx::query_scalar(
            "SELECT EXISTS
             (SELECT 1 FROM matches WHERE status = 'queued' AND requested_by IS NULL)",
        )
        .fetch_one(&mut *transaction)
        .await?;
        if is_waiting {
            return Ok(false);
        }
        let rows = sqlx::query(
            "SELECT bots.id, user_id, rating, games + open AS games,
                    games + open < $1
                    OR open = 0 AND coalesce(last, '-infinity') < now() - make_interval(mins => $2)
                    AS is_due
             FROM bots CROSS JOIN LATERAL (
                 SELECT count(*) FILTER (WHERE status = 'running') AS open,
                        max(created_at) AS last
                 FROM matches
                 WHERE (first_bot = bots.id OR second_bot = bots.id) AND requested_by IS NULL
                   AND (status = 'running' OR created_at > now() - interval '1 day')
             ) AS recent
             WHERE active",
        )
        .bind(PLACEMENT_GAMES)
        .bind(MINUTES_BETWEEN_GAMES)
        .fetch_all(&mut *transaction)
        .await?;
        let candidates = rows
            .iter()
            .map(|row| {
                Ok(Candidate {
                    bot: row.try_get("id")?,
                    owner: row.try_get("user_id")?,
                    rating: row.try_get("rating")?,
                    games: row.try_get("games")?,
                    is_due: row.try_get("is_due")?,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;

        // Draw the numbers first, because asking the system for them can fail.
        let mut numbers = [0; 4];
        for number in &mut numbers {
            *number = random_u64()?;
        }
        let mut numbers = numbers.into_iter();
        let Some((first, second)) = pairing::pair(&candidates, || numbers.next().unwrap_or(0))
        else {
            return Ok(false);
        };
        sqlx::query("INSERT INTO matches (first_bot, second_bot, seed) VALUES ($1, $2, $3)")
            .bind(first)
            .bind(second)
            .bind(new_seed()?)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(true)
    }

    /// Takes the next match from the queue. `SKIP LOCKED` lets several workers do this at the
    /// same time without waiting for each other or taking the same match.
    pub async fn take_job(&self) -> Result<Option<Job>, Error> {
        sqlx::query(
            "UPDATE matches SET status = 'failed', lease_until = NULL, finished_at = now()
             WHERE status = 'running' AND lease_until < now() AND attempts >= $1",
        )
        .bind(MAX_ATTEMPTS)
        .execute(&self.pool)
        .await?;
        let row = sqlx::query(
            "UPDATE matches
             SET status = 'running', attempts = attempts + 1,
                 lease_until = now() + make_interval(secs => $1)
             FROM bots a, bots b
             WHERE matches.id = (
                 SELECT id FROM matches
                 WHERE status = 'queued' OR status = 'running' AND lease_until < now()
                 ORDER BY id LIMIT 1
                 FOR UPDATE SKIP LOCKED
             ) AND a.id = first_bot AND b.id = second_bot
             RETURNING matches.id, attempts, seed, a.sha256 AS first, b.sha256 AS second",
        )
        .bind(LEASE_SECONDS)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(Job {
                id: row.try_get("id")?,
                attempt: row.try_get("attempts")?,
                seed: row.try_get::<i64, _>("seed")?.cast_unsigned(),
                bots: [row.try_get("first")?, row.try_get("second")?],
            })
        })
        .transpose()
    }

    /// Stores the result of a match and updates the ratings. Returns false, and changes
    /// nothing, if the match was given to another worker in the meantime.
    pub async fn finish_job(&self, job: &Job, report: &MatchReport<'_>) -> Result<bool, Error> {
        let mut transaction = self.pool.begin().await?;
        let row = sqlx::query(
            "UPDATE matches
             SET status = 'finished', lease_until = NULL, finished_at = now(), outcome = $3,
                 turns = $4, first_health = $5, second_health = $6, first_crash = $7,
                 second_crash = $8
             WHERE id = $1 AND status = 'running' AND attempts = $2
             RETURNING first_bot, second_bot, requested_by IS NULL AS is_rated",
        )
        .bind(job.id)
        .bind(job.attempt)
        .bind(report.outcome)
        .bind(report.turns)
        .bind(report.health[0])
        .bind(report.health[1])
        .bind(&report.crashes[0])
        .bind(&report.crashes[1])
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            return Ok(false);
        };
        sqlx::query("INSERT INTO replays (match_id, data) VALUES ($1, $2)")
            .bind(job.id)
            .bind(report.replay)
            .execute(&mut *transaction)
            .await?;

        if row.try_get("is_rated")? {
            let bots: [i64; 2] = [row.try_get("first_bot")?, row.try_get("second_bot")?];
            // Always locking in the same order rules out deadlocks between two matches.
            let ratings: Vec<(i64, i32)> = sqlx::query_as(
                "SELECT id, rating FROM bots WHERE id = ANY($1) ORDER BY id FOR UPDATE",
            )
            .bind(bots.as_slice())
            .fetch_all(&mut *transaction)
            .await?;
            let rating = |bot| {
                let found = ratings.iter().find(|(id, _)| *id == bot);
                found.map(|(_, rating)| *rating).ok_or(Error::RowNotFound)
            };
            let score = match report.outcome {
                1 => Score::Win,
                2 => Score::Loss,
                _ => Score::Draw,
            };
            let change = elo::change(rating(bots[0])?, rating(bots[1])?, score);
            for (bot, change) in [(bots[0], change), (bots[1], -change)] {
                sqlx::query(
                    "UPDATE bots SET rating = rating + $2, games = games + 1 WHERE id = $1",
                )
                .bind(bot)
                .bind(change)
                .execute(&mut *transaction)
                .await?;
            }
            sqlx::query("UPDATE matches SET first_change = $2, second_change = $3 WHERE id = $1")
                .bind(job.id)
                .bind(change)
                .bind(-change)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(true)
    }

    /// Gives a match back after an error. It is tried again unless it failed too often.
    pub async fn give_up_job(&self, job: &Job) -> Result<(), Error> {
        sqlx::query(
            "UPDATE matches
             SET status = CASE WHEN attempts >= $3 THEN 'failed' ELSE 'queued' END,
                 finished_at = CASE WHEN attempts >= $3 THEN now() END, lease_until = NULL
             WHERE id = $1 AND status = 'running' AND attempts = $2",
        )
        .bind(job.id)
        .bind(job.attempt)
        .bind(MAX_ATTEMPTS)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Returns up to 50 matches, newest first. `before` continues a list after that match,
    /// `bot` selects the matches of one bot.
    pub async fn matches(
        &self,
        before: Option<i64>,
        bot: Option<i64>,
    ) -> Result<Vec<MatchInfo>, Error> {
        sqlx::query_as(select_matches!(
            "WHERE ($1::bigint IS NULL OR matches.id < $1)
               AND ($2::bigint IS NULL OR first_bot = $2 OR second_bot = $2)
             ORDER BY matches.id DESC LIMIT 50"
        ))
        .bind(before)
        .bind(bot)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn match_info(&self, id: i64) -> Result<Option<MatchInfo>, Error> {
        sqlx::query_as(select_matches!("WHERE matches.id = $1"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    pub async fn replay(&self, id: i64) -> Result<Option<Vec<u8>>, Error> {
        sqlx::query_scalar("SELECT data FROM replays WHERE match_id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// Deletes the replays of old matches. Their results stay. Returns how many it deleted.
    pub async fn delete_old_replays(&self, days: i32) -> Result<u64, Error> {
        let result =
            sqlx::query("DELETE FROM replays WHERE created_at < now() - make_interval(days => $1)")
                .bind(days)
                .execute(&self.pool)
                .await?;
        Ok(result.rows_affected())
    }
}
