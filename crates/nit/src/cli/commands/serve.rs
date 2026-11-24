//! `nit serve` — run this account's daemon, in the foreground.
//!
//! Commands start one in the background when they need it; this is for
//! running it yourself, or under a service manager.

use std::io;

use clap::Args;
use nit_server::daemon::{self, DaemonError};
use nit_server::environment::{Environment, EnvironmentError};
use tokio::runtime::Runtime;
use tokio::signal::unix::{signal, SignalKind};

use crate::cli::ctx::Ctx;
use crate::cli::op::{NoOutput, Op};

#[derive(Args)]
pub struct Serve {
    /// Carry on after the terminal that started it is gone
    #[arg(long, hide = true)]
    pub detached: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error(transparent)]
    Environment(#[from] EnvironmentError),
    #[error("could not start the async runtime: {0}")]
    Runtime(#[source] io::Error),
    #[error(transparent)]
    Daemon(#[from] DaemonError),
}

impl Op for Serve {
    type Output = NoOutput;
    type Error = ServeError;

    fn run(&self, _ctx: &Ctx) -> Result<NoOutput, ServeError> {
        let environment = Environment::from_env()?;
        tracing_subscriber::fmt()
            .with_max_level(environment.log_level)
            .with_writer(io::stderr)
            .with_ansi(!self.detached)
            .init();
        let runtime = Runtime::new().map_err(ServeError::Runtime)?;
        let detached = self.detached;
        runtime.block_on(async move {
            if detached {
                tokio::spawn(outlive_the_terminal());
            }
            daemon::run(environment).await
        })?;
        Ok(NoOutput)
    }
}

/// Take the hangup a closing terminal sends, and do nothing with it.
async fn outlive_the_terminal() {
    let Ok(mut hangup) = signal(SignalKind::hangup()) else {
        return;
    };
    while hangup.recv().await.is_some() {}
}
