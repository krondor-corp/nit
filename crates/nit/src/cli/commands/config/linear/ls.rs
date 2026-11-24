//! `nit config linear ls`.

use std::fmt;

use clap::Args;
use nit_api::linear::{LinearLs, LinearLsOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Ls {}

impl Render for LinearLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.connections.is_empty() {
            return write!(f, "none: add one with `nit config linear connect <name>`");
        }
        let names: Vec<&str> = self.connections.iter().map(|c| c.name.as_str()).collect();
        write!(f, "{}", names.join("\n"))
    }
}

impl Op for Ls {
    type Output = Output<LinearLsOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&LinearLs {})?))
    }
}
