//! `nit config linear disconnect NAME`.

use std::fmt;

use clap::Args;
use nit_api::linear::{LinearDisconnect, LinearDisconnectOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Disconnect {
    pub name: String,
}

impl Render for LinearDisconnectOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "forgot the Linear connection {}", self.name)
    }
}

impl Op for Disconnect {
    type Output = Output<LinearDisconnectOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&LinearDisconnect {
            name: self.name.clone(),
        })?))
    }
}
