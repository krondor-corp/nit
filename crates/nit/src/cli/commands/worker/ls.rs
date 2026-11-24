//! `nit worker ls [REPO]`.

use clap::Args;
use nit_api::worktrees::{WorktreeLs, WorktreeLsOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output};

#[derive(Args)]
pub struct Ls {
    /// Only this repo's workers
    pub repo: Option<String>,
}

impl Op for Ls {
    type Output = Output<WorktreeLsOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&WorktreeLs {
            repo: self.repo.clone(),
            path: None,
            agents: true,
        })?))
    }
}
