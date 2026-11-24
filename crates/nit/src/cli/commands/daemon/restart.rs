//! `nit daemon restart` — what to run after upgrading nit: a running
//! daemon keeps executing the binary it started with.

use clap::Args;
use nit_core::paths::AppPaths;

use super::status::{report, Report};
use super::{stop, DaemonError};
use crate::cli::op::{Op, Output};
use crate::context::daemon;
use crate::context::AppCtx;

#[derive(Args, Debug, Clone)]
pub struct Restart {}

impl Op for Restart {
    type Context = AppPaths;
    type Error = DaemonError;
    type Output = Output<Report>;

    fn build_context(&self, app: AppCtx) -> Result<AppPaths, DaemonError> {
        Ok(app.paths)
    }

    fn run(&self, paths: AppPaths) -> Result<Self::Output, DaemonError> {
        stop(&paths)?;
        daemon::start(&paths)?;
        report(&paths)
    }
}
