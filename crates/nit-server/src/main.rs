//! The `nit-server` binary: read the config, open the database, serve
//! until told to stop.

use std::process::ExitCode;

use nit_server::config::Config;
use nit_server::db::Database;
use nit_server::runtime::{Service, ShutdownHandle};
use nit_server::server::HttpServer;
use nit_server::state::AppState;

#[tokio::main]
async fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(e) => {
            eprintln!("nit-server: {e}");
            return ExitCode::FAILURE;
        }
    };
    tracing_subscriber::fmt()
        .with_max_level(config.log_level)
        .init();

    let db = match Database::open(&config.database_path()).await {
        Ok(db) => db,
        Err(e) => {
            tracing::error!("{e}");
            return ExitCode::FAILURE;
        }
    };
    for provider in &config.auth.providers {
        if let Some(warning) = provider.startup_warning() {
            tracing::warn!("{warning}");
        }
    }
    if config.auth.google().is_some() && config.auth.admin_emails.is_empty() {
        tracing::warn!(
            "google sign-in is on but NIT_ADMIN_EMAILS is empty: nobody can create an account"
        );
    }

    let state = AppState::new(&config, db);
    let (mut handle, shutdown_rx) = ShutdownHandle::new();
    handle.push(HttpServer::spawn(state, shutdown_rx));
    handle.wait().await;
    ExitCode::SUCCESS
}
