//! `nit serve` — run this user's daemon, in the foreground.
//!
//! Commands start one in the background when they need it; this is for
//! running it yourself, or under a service manager.

use std::io;

use clap::Args;
use nit_core::paths::AppPaths;
use nit_server::daemon::{self, DaemonError};
use nit_server::environment::Environment;
use tokio::runtime::Runtime;
use tokio::signal::unix::{signal, SignalKind};

use crate::cli::op::{LogSink, NoOutput, Op};
use crate::context::AppCtx;

/// Run this user's daemon in the foreground
#[derive(Args, Debug, Clone)]
pub struct Serve {
    /// Carry on after the terminal that started it is gone
    #[arg(long, hide = true)]
    pub detached: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("could not start the async runtime: {0}")]
    Runtime(io::Error),
    #[error(transparent)]
    Daemon(#[from] DaemonError),
}

impl Op for Serve {
    type Context = AppPaths;
    type Error = ServeError;
    type Output = NoOutput;

    fn build_context(&self, app: AppCtx) -> Result<AppPaths, ServeError> {
        Ok(app.paths)
    }

    fn run(&self, paths: AppPaths) -> Result<NoOutput, ServeError> {
        let environment = Environment {
            detached: self.detached,
            ..Environment::from_env()
        };
        let runtime = Runtime::new().map_err(ServeError::Runtime)?;
        let detached = self.detached;
        runtime.block_on(async move {
            if detached {
                tokio::spawn(outlive_the_terminal());
            }
            daemon::run(paths, environment).await
        })?;
        Ok(NoOutput)
    }

    fn log_sink(&self) -> LogSink {
        LogSink::Daemon
    }
}

/// Take the hangup a closing terminal sends, and do nothing with it.
async fn outlive_the_terminal() {
    let Ok(mut hangup) = signal(SignalKind::hangup()) else {
        return;
    };
    while hangup.recv().await.is_some() {}
}
