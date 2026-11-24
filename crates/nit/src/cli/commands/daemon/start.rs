//! `nit daemon start`.

use clap::Args;
use nit_core::paths::AppPaths;

use super::status::{report, Report};
use super::DaemonError;
use crate::cli::op::{Op, Output};
use crate::context::daemon;
use crate::context::AppCtx;

#[derive(Args, Debug, Clone)]
pub struct Start {}

impl Op for Start {
    type Context = AppPaths;
    type Error = DaemonError;
    type Output = Output<Report>;

    fn build_context(&self, app: AppCtx) -> Result<AppPaths, DaemonError> {
        Ok(app.paths)
    }

    fn run(&self, paths: AppPaths) -> Result<Self::Output, DaemonError> {
        if !daemon::running(paths.socket()) {
            daemon::start(&paths)?;
        }
        report(&paths)
    }
}
