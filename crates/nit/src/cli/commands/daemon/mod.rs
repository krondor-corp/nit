//! `nit daemon …` — this user's daemon: is it running, start it, stop
//! it. Commands start it themselves when they need it, so these are for
//! looking, and for after an upgrade.
//!
//! These take nit's paths, not a [`crate::context::Ctx`]: building one
//! would start the daemon they are asking about.

mod restart;
mod start;
mod status;
mod stop;

use std::thread::sleep;
use std::time::{Duration, Instant};

use clap::Args;
use nit_api::server::{ServerInfo, ServerInfoOutput, ServerStop};
use nit_core::paths::AppPaths;
use nit_server::daemon::Lock;

use crate::cli::client::{Client, ClientError};
use crate::cli::op::{LogSink, Op};
use crate::context::daemon::{self, StartError};
use crate::context::AppCtx;

/// This user's daemon: status, start, stop, restart
#[derive(Args, Debug, Clone)]
pub struct Daemon {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// Say whether the daemon is running, and what it is
    (Status, status::Status),
    /// Start the daemon in the background, if it isn't running
    (Start, start::Start),
    /// Stop the daemon. Workers' sessions carry on
    (Stop, stop::Stop),
    /// Stop the daemon and start this version of it
    (Restart, restart::Restart),
}

impl Op for Daemon {
    type Context = AppCtx;
    type Error = OpError;
    type Output = OpOutput;

    fn build_context(&self, app: AppCtx) -> Result<AppCtx, OpError> {
        Ok(app)
    }

    fn run(&self, app: AppCtx) -> Result<OpOutput, OpError> {
        self.command.run(app)
    }

    fn log_sink(&self) -> LogSink {
        self.command.log_sink()
    }
}

/// How long a stopping daemon gets to finish: to let go of its socket,
/// then of its lock, once its jobs are done.
const STOP_TIMEOUT: Duration = Duration::from_secs(35);

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error(transparent)]
    Start(#[from] StartError),
    #[error("the daemon was asked to stop and has not finished after {}s", STOP_TIMEOUT.as_secs())]
    StillRunning,
    #[error(
        "the daemon runs in the foreground (pid {pid}), in the terminal `nit serve` was run in: \
         stop it there and run it again"
    )]
    Foreground { pid: u32 },
}

/// What the running daemon says it is; `None` when none is running.
fn info(paths: &AppPaths) -> Result<Option<ServerInfoOutput>, DaemonError> {
    if !daemon::running(paths.socket()) {
        return Ok(None);
    }
    Ok(Some(Client::new(paths.socket()).call(&ServerInfo {})?))
}

/// Stop the daemon if one is running. Whether one was.
fn stop(paths: &AppPaths) -> Result<bool, DaemonError> {
    let socket = paths.socket();
    if !daemon::running(socket) {
        return Ok(false);
    }
    Client::new(socket).call(&ServerStop {})?;
    // Gone when its lock is, not when its socket is: it lets go of the
    // socket first and may still be finishing a job, and a daemon started
    // beside it would find the lock held.
    let deadline = Instant::now() + STOP_TIMEOUT;
    while daemon::running(socket) || Lock::holder(paths).is_some() {
        if Instant::now() > deadline {
            return Err(DaemonError::StillRunning);
        }
        sleep(Duration::from_millis(50));
    }
    Ok(true)
}
