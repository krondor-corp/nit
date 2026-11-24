//! `nit config show` — print the config file.

use std::fmt;

use clap::Args;
use nit_api::agents::{ConfigGet, ConfigGetOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::cli::ui;
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Show {}

impl Render for ConfigGetOutput {
    /// The text alone, so it can be piped or compared.
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.toml.trim_end())
    }
}

impl Op for Show {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<ConfigGetOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        let config = ctx.client.call(&ConfigGet {})?;
        ui::progress(&config.path);
        Ok(Output(config))
    }
}
