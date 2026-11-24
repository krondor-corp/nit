//! `nit config agent status` — whether nit's hooks are in each harness's settings.

use clap::Args;
use nit_api::agents::{AgentHooksOutput, HooksAction};

use super::hooks;
use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output};

#[derive(Args)]
pub struct Status {}

impl Op for Status {
    type Output = Output<AgentHooksOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        hooks(ctx, HooksAction::Status, false)
    }
}
