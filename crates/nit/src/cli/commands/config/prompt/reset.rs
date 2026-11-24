//! `nit config prompt reset`.

use clap::Args;
use nit_api::prompt::{PromptInfo, PromptReset};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output};
use crate::cli::ui;

#[derive(Args)]
pub struct Reset {}

impl Op for Reset {
    type Output = Output<PromptInfo>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        let prompt = ctx.client()?.call(&PromptReset {})?;
        ui::success("back to the system prompt nit ships");
        Ok(Output(prompt))
    }
}
