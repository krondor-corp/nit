//! Running the daemon: one process, for the one OS account it runs as.
//!
//! It binds the account's socket before anything else, so a second
//! daemon for the same account finds the first and stops.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use chrono::Utc;
use nit_core::agents::config_path;
use nit_core::{Agents, AgentsError};

use crate::briefing::BRIEFING_FILE;
use crate::config::Config;
use crate::db::{Database, DatabaseError};
use crate::mux::{self, MuxError};
use crate::pickup::PickupService;
use crate::runtime::{Service, ShutdownHandle};
use crate::server::{bind_socket, HttpServer, SocketError, SocketServer};
use crate::state::{AppState, Place};
use crate::worktrees::Worktree;

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error(transparent)]
    Socket(#[from] SocketError),
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Query(#[from] sqlx::Error),
    #[error(transparent)]
    Mux(#[from] MuxError),
    #[error("{}: {source}", .path.display())]
    DataDir {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(transparent)]
    Agents(#[from] AgentsError),
}

/// Serve until a signal or a request to stop.
pub async fn run(config: Config) -> Result<(), DaemonError> {
    let listener = bind_socket(&config.socket).await?;
    let db = Database::open(&config.database_path()).await?;
    let mux = mux::from_config(&config.mux, config.mux_server.clone())?;
    // Opening the database made the directory.
    let data_dir = fs::canonicalize(&config.data_dir).map_err(|source| DaemonError::DataDir {
        path: config.data_dir.clone(),
        source,
    })?;
    let interrupted = Worktree::fail_interrupted(&db).await?;
    if interrupted > 0 {
        tracing::warn!("{interrupted} worker(s) were mid-setup when the daemon last stopped");
    }
    let config_file = config_path()?;
    // Read again at each spawn; said now so a mistake isn't found then.
    match Agents::load_from(&config_file) {
        Ok(agents) => {
            let names: Vec<_> = agents.agents().map(|(name, _)| name).collect();
            tracing::info!(
                "agents: {} (default {}), from {}",
                names.join(", "),
                agents.default_name(),
                config_file.display()
            );
        }
        Err(e) => tracing::warn!("no worker can use a configured agent until this is fixed: {e}"),
    }
    let place = Place {
        data_dir,
        socket: config.socket.clone(),
        listen_address: config.listen_address,
        briefing_file: config_file.with_file_name(BRIEFING_FILE),
        config_file,
        started_at: Utc::now(),
        linear_url: config.linear_url.clone(),
        pickup_interval_secs: config.pickup_interval_secs,
    };
    let state = AppState::new(db, place, mux);
    let stop = Arc::clone(&state.stop);
    let (mut handle, shutdown_rx) = ShutdownHandle::new();
    handle.push((
        "socket",
        tokio::spawn(SocketServer::serve(
            state.clone(),
            listener,
            shutdown_rx.clone(),
        )),
    ));
    handle.push(PickupService::spawn(state.clone(), shutdown_rx.clone()));
    if config.listen_address.is_some() {
        handle.push(HttpServer::spawn(state, shutdown_rx));
    }
    handle.wait(&stop).await;
    Ok(())
}
