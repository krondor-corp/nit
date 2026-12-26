//! Running the daemon: one process, for the one OS user it runs as.
//!
//! It takes its lock ([`Lock`]) before anything else, and holds it until
//! everything has stopped: a second daemon on the same data finds it
//! held and stops, and whoever waits for a daemon to be gone waits on
//! it. Then it binds the user's socket, and five services run until it
//! is told to stop: the socket, the job workers, the reconciler of the
//! repos the config declares, the listener to profiles' Telegram bots,
//! and the scheduler that enqueues the periodic jobs. A job still running when it stops is run
//! again by the next daemon.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::process;
use std::sync::Arc;

use nit_core::config::{Config, MuxKind};
use nit_core::paths::AppPaths;

use crate::database::{Database, DatabaseSetupError};
use crate::environment::Environment;
use crate::mux::{self, MuxError};
use crate::repos::Reconciler;
use crate::runtime::{Ended, Service, ShutdownHandle};
use crate::scheduler::Scheduler;
use crate::server::{bind_socket, SocketError, SocketServer};
use crate::state::AppState;
use crate::tasks::TaskWorker;
use crate::telegram::Listener;

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error("a nit daemon is already running on {data} (pid {pid})")]
    Running { data: String, pid: String },
    #[error("could not take the daemon's lock {path}: {error}")]
    Lock { path: String, error: io::Error },
    #[error(transparent)]
    Socket(#[from] SocketError),
    #[error(transparent)]
    Database(#[from] DatabaseSetupError),
    #[error(transparent)]
    Mux(#[from] MuxError),
    #[error(transparent)]
    Ended(#[from] Ended),
}

/// The daemon's lock on its data: an exclusive lock on `daemon.lock`,
/// with its pid written in it, held for as long as the value lives. The
/// operating system lets it go when the process ends, however it ends,
/// so one left by a daemon that died is no obstacle.
///
/// NOTE(canonical): this, not the socket, is what says a daemon is
/// running on a data directory. A socket can be stale, or already let go
/// by a daemon that is still finishing its jobs.
pub struct Lock {
    _held: File,
}

impl Lock {
    /// Take it, or say which daemon has it.
    pub fn take(paths: &AppPaths) -> Result<Self, DaemonError> {
        let path = paths.daemon_lock();
        let failed = |error| DaemonError::Lock {
            path: path.display().to_string(),
            error,
        };
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(failed)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                let mut pid = String::new();
                // Its holder's pid, if it has written it yet.
                let _ = file.read_to_string(&mut pid);
                return Err(DaemonError::Running {
                    data: paths.data_dir().display().to_string(),
                    pid: pid.trim().to_string(),
                });
            }
            Err(TryLockError::Error(error)) => return Err(failed(error)),
        }
        file.set_len(0).map_err(failed)?;
        write!(file, "{}", process::id()).map_err(failed)?;
        Ok(Self { _held: file })
    }

    /// The pid of the daemon holding it, if one is: for those asking
    /// from outside.
    pub fn holder(paths: &AppPaths) -> Option<String> {
        let mut file = File::open(paths.daemon_lock()).ok()?;
        match file.try_lock() {
            // Nobody had it: it is let go again as `file` is dropped.
            Ok(()) => None,
            Err(TryLockError::WouldBlock) => {
                let mut pid = String::new();
                let _ = file.read_to_string(&mut pid);
                Some(pid.trim().to_string())
            }
            Err(TryLockError::Error(_)) => None,
        }
    }
}

/// Serve until a signal or a request to stop, or until a service ends on
/// its own, which is an error.
pub async fn run(paths: AppPaths, environment: Environment) -> Result<(), DaemonError> {
    // Held until this returns: after every service has stopped.
    let _lock = Lock::take(&paths)?;
    let listener = bind_socket(paths.socket()).await?;
    let db = Database::open(&paths.database()).await?;
    let config_file = paths.config_file();
    let config = Config::load_from(&config_file);
    // `NIT_MUX`, else the config's, else rex.
    let kind = match &environment.mux {
        Some(named) => named.parse().map_err(MuxError::Unknown)?,
        None => config
            .as_ref()
            .ok()
            .and_then(Config::mux)
            .unwrap_or(MuxKind::Rex),
    };
    if !mux::installed(kind.as_str()) {
        tracing::warn!(
            "`{kind}` is not on this daemon's PATH: no worker can start until it is. To use \
             another multiplexer, set `mux` in {}",
            config_file.display()
        );
    }
    let mux = mux::from_config(kind, environment.mux_server.clone());
    // Read again at each spawn; said now so a mistake isn't found then.
    match config {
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
    handle.push(Reconciler::spawn(state.clone(), shutdown_rx.clone()));
    handle.push(Listener::spawn(state.clone(), shutdown_rx.clone()));
    handle.push(Scheduler::spawn(state, shutdown_rx));
    handle.wait(&stop).await?;
    Ok(())
}
