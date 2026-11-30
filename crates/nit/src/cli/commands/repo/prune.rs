//! `nit repo prune NAME [--dry-run]`.

use std::fmt;

use clap::Args;
use nit_api::repos::{RepoPrune, RepoPruneOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Prune {
    /// The repo's name
    pub name: String,

    /// Say what would go, and change nothing
    #[arg(long)]
    pub dry_run: bool,
}

impl Render for RepoPruneOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let verb = if self.dry_run {
            "would let go of"
        } else {
            "let go of"
        };
        write!(
            f,
            "{}: {verb} {} snapshots of {} removed workers; kept {} of the workers here",
            self.repo, self.snapshots, self.workers, self.kept
        )
    }
}

impl Op for Prune {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<RepoPruneOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&RepoPrune {
            repo: self.name.clone(),
            dry_run: self.dry_run,
        })?))
    }
}
