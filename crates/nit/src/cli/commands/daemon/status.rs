//! `nit daemon status`.

use std::fmt;

use clap::Args;
use nit_api::server::ServerInfoOutput;
use serde::Serialize;

use super::{info, DaemonError};
use crate::cli::ctx::Ctx;
use crate::cli::daemon;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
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
        if let Some(address) = &daemon.listen_address {
            writeln!(f, "  tcp     {address}")?;
        }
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

pub(super) fn report(ctx: &Ctx) -> Result<Output<Report>, DaemonError> {
    let daemon = info(ctx)?;
    Ok(Output(Report {
        running: daemon.is_some(),
        cli_version: env!("CARGO_PKG_VERSION"),
        daemon,
        log: daemon::log_path().map(|p| p.display().to_string()),
    }))
}

impl Op for Status {
    type Output = Output<Report>;
    type Error = DaemonError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, DaemonError> {
        report(ctx)
    }
}
