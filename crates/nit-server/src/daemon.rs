//! Running the daemon: one process, for the one OS account it runs as.
//!
//! It binds the account's socket before anything else, so a second
//! daemon for the same account finds the first and stops. Then three
//! services run until it is told to stop: the socket, the job workers,
//! and the scheduler that enqueues the periodic jobs. A job still running
//! when it stops is run again by the next daemon.

use std::sync::Arc;

use nit_core::config::Config;
use nit_core::paths::AppPaths;

use crate::database::{Database, DatabaseSetupError};
use crate::environment::Environment;
use crate::mux::{self, MuxError};
use crate::runtime::{Service, ShutdownHandle};
use crate::scheduler::Scheduler;
use crate::server::{bind_socket, SocketError, SocketServer};
use crate::state::AppState;
use crate::tasks::TaskWorker;

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error(transparent)]
    Socket(#[from] SocketError),
    #[error(transparent)]
    Database(#[from] DatabaseSetupError),
    #[error(transparent)]
    Mux(#[from] MuxError),
}

/// Serve until a signal or a request to stop.
pub async fn run(paths: AppPaths, environment: Environment) -> Result<(), DaemonError> {
    let listener = bind_socket(paths.socket()).await?;
    let db = Database::open(&paths.database()).await?;
    let mux = mux::from_config(&environment.mux, environment.mux_server.clone())?;
    let config_file = paths.config_file();
    // Read again at each spawn; said now so a mistake isn't found then.
    match Config::load_from(&config_file) {
        Ok(config) => {
            let names: Vec<_> = config.agents().map(|(name, _)| name.as_str()).collect();
            tracing::info!(
                "agents: {} (default {}), from {}",
                names.join(", "),
                config.default_name(),
                config_file.display()
            );
        }
        Err(e) => tracing::warn!("no worker can use a configured agent until this is fixed: {e}"),
    }
    let state = AppState::new(db, paths, environment, mux);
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
    handle.push(TaskWorker::spawn(state.clone(), shutdown_rx.clone()));
    handle.push(Scheduler::spawn(state, shutdown_rx));
    handle.wait(&stop).await;
    Ok(())
}
