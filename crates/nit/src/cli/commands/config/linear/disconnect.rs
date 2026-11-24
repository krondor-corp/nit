//! `nit config linear disconnect NAME`.

use std::fmt;

use clap::Args;
use nit_api::linear::{LinearDisconnect, LinearDisconnectOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Disconnect {
    pub name: String,
}

impl Render for LinearDisconnectOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "forgot the Linear connection {}", self.name)
    }
}

impl Op for Disconnect {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<LinearDisconnectOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&LinearDisconnect {
            name: self.name.clone(),
        })?))
    }
}
