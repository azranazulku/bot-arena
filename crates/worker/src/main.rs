#![forbid(unsafe_code)]

use std::env;
use std::error::Error;

use arena_store::{BotFiles, Store};
use worker::Worker;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().init();
    let worker = Worker {
        store: Store::connect(&variable("DATABASE_URL")?).await?,
        files: BotFiles::new(variable("BOTS_DIR")?),
        runner: variable("RUNNER_SOCKET")?.into(),
    };
    let parallel: usize = variable("PARALLEL_MATCHES")?.parse()?;
    tracing::info!("playing up to {parallel} matches at a time");
    for _ in 0..parallel {
        let worker = worker.clone();
        tokio::spawn(async move { worker.run().await });
    }
    worker.clean_up().await;
    Ok(())
}

fn variable(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("the environment variable {name} is missing"))
}
