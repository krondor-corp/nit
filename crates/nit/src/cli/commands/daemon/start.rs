//! `nit daemon start`.

use clap::Args;

use super::status::{report, Report};
use super::{socket, DaemonError};
use crate::cli::ctx::Ctx;
use crate::cli::daemon;
use crate::cli::op::{Op, Output};

#[derive(Args)]
pub struct Start {}

impl Op for Start {
    type Output = Output<Report>;
    type Error = DaemonError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, DaemonError> {
        let socket = socket(ctx)?;
        if !daemon::running(socket) {
            daemon::start(socket)?;
        }
        report(ctx)
    }
}
