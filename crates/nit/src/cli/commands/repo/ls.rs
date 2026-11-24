//! `nit repo ls`.

use std::fmt;

use clap::Args;
use nit_api::repos::{RepoLs, RepoLsOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Ls {}

impl Render for RepoLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.repos.is_empty() {
            return write!(f, "no repos: add one with `nit repo add <name> <path>`");
        }
        let width = self.repos.iter().map(|r| r.name.len()).max().unwrap_or(0);
        for (i, repo) in self.repos.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{:<width$}  {}", repo.name, repo.path)?;
        }
        Ok(())
    }
}

impl Op for Ls {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<RepoLsOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&RepoLs {})?))
    }
}
