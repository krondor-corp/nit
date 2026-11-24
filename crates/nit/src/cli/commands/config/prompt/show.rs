//! `nit config prompt show`.

use clap::Args;
use nit_api::prompt::{PromptGet, PromptInfo};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output};
use crate::cli::ui;

#[derive(Args)]
pub struct Show {}

impl Op for Show {
    type Output = Output<PromptInfo>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        let prompt = ctx.client()?.call(&PromptGet {})?;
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
