#![forbid(unsafe_code)]

use std::env;
use std::error::Error;
use std::net::SocketAddr;
use std::time::Duration;

use arena_store::{BotFiles, Limits, Store};
use server::{
    App, ConnectionLimits, GitHub, add_built_in_bots, parse_origin, parse_storage_limit, router,
    serve,
};
use tokio::net::TcpListener;

/// Unused files in the directory of the bots are removed once they are this old.
const UNUSED_FILE_AGE: Duration = Duration::from_secs(10 * 60);

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    match env::args().nth(1).as_deref() {
        None => run().await,
        Some("check-health") => check_health().await,
        Some(_) => Err("usage: server [check-health]".into()),
    }
}

/// Fails unless the server in the same container works.
async fn check_health() -> Result<(), Box<dyn Error>> {
    let address: SocketAddr = variable("LISTEN")?.parse()?;
    let url = format!("http://localhost:{}/api/health", address.port());
    reqwest::get(url).await?.error_for_status()?;
    Ok(())
}

async fn run() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().init();
    let store = Store::connect(&variable("DATABASE_URL")?).await?;
    store.migrate().await?;
    let files = BotFiles::new(variable("BOTS_DIR")?);
    add_built_in_bots(&store, &files, variable("BUILT_IN_BOTS_DIR")?.as_ref()).await?;
    match store.remove_unused_files(&files, UNUSED_FILE_AGE).await {
        Ok(0) => {}
        Ok(count) => tracing::info!("removed {count} unused files"),
        // The files only take up space, so the server can start anyway.
        Err(error) => tracing::error!("cannot remove unused files: {error}"),
    }

    let client_id = env::var("GITHUB_CLIENT_ID").unwrap_or_default();
    let client_secret = env::var("GITHUB_CLIENT_SECRET").unwrap_or_default();
    let github = if client_id.is_empty() || client_secret.is_empty() {
        tracing::warn!("GITHUB_CLIENT_ID or GITHUB_CLIENT_SECRET is empty: nobody can log in");
        None
    } else {
        Some(GitHub::new(client_id, client_secret)?)
    };
    let mut limits = Limits::default();
    if let Ok(mebibytes) = env::var("MAX_STORED_MIB") {
        limits.stored_bytes =
            parse_storage_limit(&mebibytes).map_err(|error| format!("MAX_STORED_MIB: {error}"))?;
    }
    let app = App {
        store,
        files,
        limits,
        github,
        origin: parse_origin(&variable("PUBLIC_URL")?)?,
        web_dir: variable("WEB_DIR")?.into(),
    };
    let listener = TcpListener::bind(variable("LISTEN")?).await?;
    tracing::info!("the server is available at {}", app.origin);
    serve(listener, router(app), ConnectionLimits::default()).await;
    Ok(())
}

fn variable(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("the environment variable {name} is missing"))
}
