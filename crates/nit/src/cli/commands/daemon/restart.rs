//! `nit daemon restart` — what to run after upgrading nit: a running
//! daemon keeps executing the binary it started with.

use clap::Args;

use super::status::{report, Report};
use super::{socket, stop, DaemonError};
use crate::cli::ctx::Ctx;
use crate::cli::daemon;
use crate::cli::op::{Op, Output};

#[derive(Args)]
pub struct Restart {}

impl Op for Restart {
    type Output = Output<Report>;
    type Error = DaemonError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, DaemonError> {
        stop(ctx)?;
        daemon::start(socket(ctx)?)?;
        report(ctx)
    }
}
