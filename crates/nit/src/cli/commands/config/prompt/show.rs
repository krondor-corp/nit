//! `nit config prompt show`.

use clap::Args;
use nit_api::prompt::{PromptGet, PromptInfo};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output};
use crate::cli::ui;
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Show {}

impl Op for Show {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<PromptInfo>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        let prompt = ctx.client.call(&PromptGet {})?;
        if prompt.shipped {
            ui::progress(
                "this is the system prompt nit ships; `nit config prompt edit` makes it yours",
            );
        } else {
            ui::progress(&format!("your own system prompt ({})", prompt.path));
        }
        Ok(Output(prompt))
    }
}
