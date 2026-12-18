#![forbid(unsafe_code)]
//! Takes matches from the queue, has them played by the runner and stores the results.
//!
//! The worker can use the database, so it never runs a bot itself. The runner does that, in
//! a place without a network. Its answers are checked before they are stored.

mod check;

use std::error::Error;
use std::path::PathBuf;
use std::time::Duration;

use arena_runner::client;
use arena_runner::protocol::{Request, Response};
use arena_store::{BotFiles, Job, Store};
use tokio::task::spawn_blocking;
use tokio::time::sleep;

pub use check::check_replay;

/// A little more than the runner needs at most, and less than the lease of a match.
const RUNNER_TIMEOUT: Duration = Duration::from_secs(35);
/// How long to wait when there is nothing to do, or after an error.
const PAUSE: Duration = Duration::from_secs(1);
/// After this many days, only the result of a match is kept.
const REPLAY_DAYS: i32 = 30;

type AnyError = Box<dyn Error + Send + Sync>;

#[derive(Debug, Clone)]
pub struct Worker {
    pub store: Store,
    pub files: BotFiles,
    /// The runner's socket.
    pub runner: PathBuf,
}

impl Worker {
    /// Plays matches for ever. Several of these can run at the same time.
    pub async fn run(&self) {
        loop {
            match self.step().await {
                Ok(true) => {}
                Ok(false) => sleep(PAUSE).await,
                Err(error) => {
                    tracing::error!("{error}");
                    sleep(PAUSE).await;
                }
            }
        }
    }

    /// Schedules a ladder match if one is due, and plays the next match in the queue.
    /// Returns false if there is none.
    pub async fn step(&self) -> Result<bool, AnyError> {
        self.store.schedule_ladder_match().await?;
        let Some(job) = self.store.take_job().await? else {
            return Ok(false);
        };
        if let Err(error) = self.play(&job).await {
            self.store.give_up_job(&job).await?;
            return Err(format!("match {}: {error}", job.id).into());
        }
        Ok(true)
    }

    async fn play(&self, job: &Job) -> Result<(), AnyError> {
        let (files, runner) = (self.files.clone(), self.runner.clone());
        let (bots, seed) = (job.bots, job.seed);
        // Files and the socket block, so they are used outside the async threads.
        let replay = spawn_blocking(move || -> Result<Vec<u8>, AnyError> {
            let request = Request {
                seed,
                bots: [files.load(&bots[0])?, files.load(&bots[1])?],
            };
            match client::play(&runner, &request, RUNNER_TIMEOUT)? {
                Response::Played(replay) => Ok(replay),
                // The text comes from the runner, so it is quoted.
                Response::Failed(reason) => Err(format!("runner: {reason:?}").into()),
            }
        })
        .await??;

        let report = check_replay(seed, &replay)?;
        if self.store.finish_job(job, &report).await? {
            tracing::info!(
                "match {} finished: outcome {} after {} turns",
                job.id,
                report.outcome,
                report.turns
            );
        }
        Ok(())
    }

    /// Deletes old replays once an hour.
    pub async fn clean_up(&self) {
        loop {
            match self.store.delete_old_replays(REPLAY_DAYS).await {
                Ok(0) => {}
                Ok(count) => tracing::info!("deleted {count} old replays"),
                Err(error) => tracing::error!("cannot delete old replays: {error}"),
            }
            sleep(Duration::from_secs(60 * 60)).await;
        }
    }
}
