//! `nit daemon restart` — what to run after upgrading nit: a running
//! daemon keeps executing the binary it started with.

use clap::Args;
use nit_core::paths::AppPaths;

use super::status::{report, Report};
use super::{info, stop, DaemonError};
use crate::cli::op::{Op, Output};
use crate::context::daemon;
use crate::context::AppCtx;

#[derive(Args, Debug, Clone)]
pub struct Restart {
    /// Only if one is running in the background: start none, and leave
    /// one running in a terminal to whoever started it (what `make
    /// install` asks)
    #[arg(long)]
    pub if_running: bool,
}

impl Op for Restart {
    type Context = AppPaths;
    type Error = DaemonError;
    type Output = Output<Report>;

    fn build_context(&self, app: AppCtx) -> Result<AppPaths, DaemonError> {
        Ok(app.paths)
    }

    fn run(&self, paths: AppPaths) -> Result<Self::Output, DaemonError> {
        match info(&paths)? {
            None if self.if_running => return report(&paths),
            // In a terminal, with that terminal's environment: one started
            // from here would be another daemon, not that one again.
            Some(daemon) if !daemon.detached => {
                if !self.if_running {
                    return Err(DaemonError::Foreground { pid: daemon.pid });
                }
                let Output(mut said) = report(&paths)?;
                said.note = Some(format!(
                    "it runs in the foreground (pid {}): stop it there and run `nit serve` \
                     again to run this nit",
                    daemon.pid
                ));
                return Ok(Output(said));
            }
            _ => {}
        }
        stop(&paths)?;
        daemon::start(&paths)?;
        report(&paths)
    }
}
