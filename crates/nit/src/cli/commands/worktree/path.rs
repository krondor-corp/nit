//! `nit worktree path <branch>` — for `cd "$(nit wt path <branch>)"`.

use std::fmt;

use clap::Args;
use nit_api::worktrees::WorktreeLs;

use super::{Where, WorktreeError};
use crate::cli::op::Op;
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Path {
    /// The worktree's branch
    pub branch: String,

    #[command(flatten)]
    pub place: Where,
}

#[derive(Debug)]
pub struct PathOutput(String);

impl fmt::Display for PathOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Op for Path {
    type Context = Ctx;
    type Error = WorktreeError;
    type Output = PathOutput;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, WorktreeError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<PathOutput, WorktreeError> {
        let (repo, path) = self.place.named()?;
        let listed = ctx.client.call(&WorktreeLs {
            repo,
            path,
            agents: false,
        })?;
        listed
            .worktrees
            .into_iter()
            .find(|w| w.branch == self.branch)
            .and_then(|w| w.path)
            .map(PathOutput)
            .ok_or_else(|| WorktreeError::NotFound(self.branch.clone()))
    }
}
