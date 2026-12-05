//! `nit daemon status`.

use std::fmt;

use clap::Args;
use nit_api::server::ServerInfoOutput;
use nit_core::paths::AppPaths;
use nit_core::VERSION;
use nit_server::daemon::Lock;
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
    /// The socket it was asked on.
    pub socket: String,
    /// The pid holding the daemon's lock while none answers: one that is
    /// starting, or finishing its jobs as it stops.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
    /// Where a daemon started in the background writes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    /// Something to do about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Render for Report {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(daemon) = &self.daemon else {
            return match &self.holder {
                Some(pid) => write!(
                    f,
                    "not answering on {}: a daemon (pid {pid}) is starting, or finishing as it stops",
                    self.socket
                ),
                None => write!(f, "not running on {}", self.socket),
            };
        };
        let how = if daemon.detached {
            "background"
        } else {
            "foreground"
        };
        writeln!(
            f,
            "running  nit {} · pid {} · {how} · since {}",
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
                "\nthis nit is {}: restart the daemon to run it",
                self.cli_version
            )?;
        }
        if let Some(note) = &self.note {
            write!(f, "\n{note}")?;
        }
        Ok(())
    }
}

pub(super) fn report(paths: &AppPaths) -> Result<Output<Report>, DaemonError> {
    let daemon = info(paths)?;
    // Only a daemon in the background writes there: one in a terminal
    // says what it says in that terminal.
    let log = daemon
        .as_ref()
        .is_some_and(|daemon| daemon.detached)
        .then(|| paths.daemon_log().display().to_string());
    Ok(Output(Report {
        running: daemon.is_some(),
        cli_version: VERSION,
        holder: match daemon {
            Some(_) => None,
            None => Lock::holder(paths),
        },
        daemon,
        socket: paths.socket().display().to_string(),
        log,
        note: None,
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
