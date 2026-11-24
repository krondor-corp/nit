//! `nit repo rm NAME`.

use std::fmt;

use clap::Args;
use nit_api::repos::{RepoRm, RepoRmOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Rm {
    /// The repo's name
    pub name: String,
}

impl Render for RepoRmOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "forgot {} (nothing on disk was touched)", self.name)
    }
}

impl Op for Rm {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<RepoRmOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&RepoRm {
            name: self.name.clone(),
        })?))
    }
}
