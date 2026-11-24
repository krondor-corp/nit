//! `nit daemon …` — this account's daemon: is it running, start it, stop
//! it. Commands start it themselves when they need it, so these are for
//! looking, and for after an upgrade.

pub mod restart;
pub mod start;
pub mod status;
pub mod stop;

use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use nit_api::server::{ServerInfo, ServerInfoOutput, ServerStop};

use crate::cli::client::ClientError;
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::daemon::{self, StartError};
use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum DaemonCommand {
        /// Say whether the daemon is running, and what it is
        Status(status::Status),
        /// Start the daemon in the background, if it isn't running
        Start(start::Start),
        /// Stop the daemon. Workers' sessions carry on
        Stop(stop::Stop),
        /// Stop the daemon and start this version of it
        Restart(restart::Restart),
    }
}

/// How long a stopping daemon gets to let go of its socket.
const STOP_TIMEOUT: Duration = Duration::from_secs(35);

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error(transparent)]
    Start(#[from] StartError),
    #[error("`nit daemon` is for this account's own daemon: leave out --server")]
    NotLocal,
    #[error("the daemon was asked to stop and is still answering after {}s", STOP_TIMEOUT.as_secs())]
    StillRunning,
}

fn socket(ctx: &Ctx) -> Result<&Path, DaemonError> {
    ctx.socket().ok_or(DaemonError::NotLocal)
}

/// What the running daemon says it is; `None` when none is running.
fn info(ctx: &Ctx) -> Result<Option<ServerInfoOutput>, DaemonError> {
    if !daemon::running(socket(ctx)?) {
        return Ok(None);
    }
    Ok(Some(ctx.client_as_is().call(&ServerInfo {})?))
}

/// Stop the daemon if one is running. Whether one was.
fn stop(ctx: &Ctx) -> Result<bool, DaemonError> {
    let socket = socket(ctx)?;
    if !daemon::running(socket) {
        return Ok(false);
    }
    ctx.client_as_is().call(&ServerStop {})?;
    let deadline = Instant::now() + STOP_TIMEOUT;
    while daemon::running(socket) {
        if Instant::now() > deadline {
            return Err(DaemonError::StillRunning);
        }
        sleep(Duration::from_millis(50));
    }
    Ok(true)
}
