//! `nit config prompt reset`.

use clap::Args;
use nit_api::prompt::{PromptInfo, PromptReset};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output};
use crate::cli::ui;
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Reset {}

impl Op for Reset {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<PromptInfo>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        let prompt = ctx.client.call(&PromptReset {})?;
        ui::success("back to the system prompt nit ships");
        Ok(Output(prompt))
    }
}
