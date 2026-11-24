//! `nit daemon stop`.

use clap::Args;
use nit_core::paths::AppPaths;

use super::{stop, DaemonError};
use crate::cli::op::{NoOutput, Op};
use crate::cli::ui;
use crate::context::AppCtx;

#[derive(Args, Debug, Clone)]
pub struct Stop {}

impl Op for Stop {
    type Context = AppPaths;
    type Error = DaemonError;
    type Output = NoOutput;

    fn build_context(&self, app: AppCtx) -> Result<AppPaths, DaemonError> {
        Ok(app.paths)
    }

    fn run(&self, paths: AppPaths) -> Result<NoOutput, DaemonError> {
        if stop(&paths)? {
            ui::success("stopped the nit daemon");
        } else {
            ui::progress("the nit daemon was not running");
        }
        Ok(NoOutput)
    }
}
