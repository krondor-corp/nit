//! `nit repo rm NAME`.

use std::fmt;

use clap::Args;
use nit_api::repos::{RepoRm, RepoRmOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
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
    type Output = Output<RepoRmOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&RepoRm {
            name: self.name.clone(),
        })?))
    }
}
