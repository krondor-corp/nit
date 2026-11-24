//! `nit daemon stop`.

use clap::Args;

use super::{stop, DaemonError};
use crate::cli::ctx::Ctx;
use crate::cli::op::{NoOutput, Op};
use crate::cli::ui;

#[derive(Args)]
pub struct Stop {}

impl Op for Stop {
    type Output = NoOutput;
    type Error = DaemonError;

    fn run(&self, ctx: &Ctx) -> Result<NoOutput, DaemonError> {
        if stop(ctx)? {
            ui::success("stopped the nit daemon");
        } else {
            ui::progress("the nit daemon was not running");
        }
        Ok(NoOutput)
    }
}
