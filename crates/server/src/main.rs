#![forbid(unsafe_code)]

use std::env;
use std::error::Error;

use arena_store::Store;
use server::{App, GitHub, parse_origin, router};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().init();
    let store = Store::connect(&variable("DATABASE_URL")?).await?;
    store.migrate().await?;

    let client_id = env::var("GITHUB_CLIENT_ID").unwrap_or_default();
    let client_secret = env::var("GITHUB_CLIENT_SECRET").unwrap_or_default();
    let github = if client_id.is_empty() || client_secret.is_empty() {
        tracing::warn!("GITHUB_CLIENT_ID or GITHUB_CLIENT_SECRET is empty: nobody can log in");
        None
    } else {
        Some(GitHub::new(client_id, client_secret)?)
    };
    let app = App {
        store,
        github,
        origin: parse_origin(&variable("PUBLIC_URL")?)?,
        web_dir: variable("WEB_DIR")?.into(),
    };
    let listener = TcpListener::bind(variable("LISTEN")?).await?;
    tracing::info!("the server is available at {}", app.origin);
    axum::serve(listener, router(app)).await?;
    Ok(())
}

fn variable(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("the environment variable {name} is missing"))
}
