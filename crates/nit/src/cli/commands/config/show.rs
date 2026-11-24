//! `nit config show` — print the config file.

use std::fmt;

use clap::Args;
use nit_api::agents::{ConfigGet, ConfigGetOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};
use crate::cli::ui;

#[derive(Args)]
pub struct Show {}

impl Render for ConfigGetOutput {
    /// The text alone, so it can be piped or compared.
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.toml.trim_end())
    }
}

impl Op for Show {
    type Output = Output<ConfigGetOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        let config = ctx.client()?.call(&ConfigGet {})?;
        ui::progress(&config.path);
        Ok(Output(config))
    }
}
