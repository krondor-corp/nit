//! `nit daemon status`.

use std::fmt;

use clap::Args;
use nit_api::server::ServerInfoOutput;
use nit_core::paths::AppPaths;
use serde::Serialize;

use super::{info, DaemonError};
use crate::cli::op::{Op, Output, Render};
use crate::context::AppCtx;

#[derive(Args, Debug, Clone)]
pub struct Status {}

/// The daemon as it is, next to the nit that asked.
#[derive(Debug, Serialize)]
pub struct Report {
    pub running: bool,
    /// This command's own version: what a restart would run.
    pub cli_version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daemon: Option<ServerInfoOutput>,
    /// Where a daemon started in the background writes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
}

impl Render for Report {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(daemon) = &self.daemon else {
            return write!(f, "not running (a command that needs it starts it)");
        };
        writeln!(
            f,
            "running  nit {} · pid {} · since {}",
            daemon.version, daemon.pid, daemon.started_at
        )?;
        writeln!(f, "  socket  {}", daemon.socket)?;
        writeln!(f, "  data    {}", daemon.data_dir)?;
        write!(f, "  mux     {}", daemon.mux)?;
        if let Some(log) = &self.log {
            write!(f, "\n  log     {log}")?;
        }
        if daemon.version != self.cli_version {
            write!(
                f,
                "\nthis nit is {}: `nit daemon restart` to run it",
                self.cli_version
            )?;
        }
        Ok(())
    }
}

pub(super) fn report(paths: &AppPaths) -> Result<Output<Report>, DaemonError> {
    let daemon = info(paths)?;
    Ok(Output(Report {
        running: daemon.is_some(),
        cli_version: env!("CARGO_PKG_VERSION"),
        daemon,
        log: Some(paths.daemon_log().display().to_string()),
    }))
}

impl Op for Status {
    type Context = AppPaths;
    type Error = DaemonError;
    type Output = Output<Report>;

    fn build_context(&self, app: AppCtx) -> Result<AppPaths, DaemonError> {
        Ok(app.paths)
    }

    fn run(&self, paths: AppPaths) -> Result<Self::Output, DaemonError> {
        report(&paths)
    }
}
