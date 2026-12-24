//! `worktree_rm` — take a worktree down, and its agent with it.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::WorktreeRmOutput;
use nit_core::names::Branch;

use crate::server::procedures::repos::RepoRef;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::Worktree;

pub use nit_api::worktrees::WorktreeRm;

#[async_trait]
impl Procedure for WorktreeRm {
    fn description() -> &'static str {
        "Removes a worktree nit tracks: ends its agent's session and revokes its key if it has \
         them, and removes the worktree. The branch is kept. A worktree with uncommitted or \
         untracked changes is refused unless `force`. A worker in a profile's home is ended and \
         forgotten; the home, and all in it, stays, forced or not."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeRmOutput, ProcedureError> {
        let branch = Branch::parse(&self.branch)?;
        let place = RepoRef {
            repo: self.repo.as_deref(),
            path: self.path.as_deref(),
        };
        let repo = place.resolve(ctx).await?;
        let worktree = Worktree::tracked(repo.name(), &branch, &ctx.state.db).await?;
        worktree.remove(self.force, ctx.state).await?;
        Ok(WorktreeRmOutput {
            repo: repo.name().to_string(),
            branch: branch.to_string(),
        })
    }
}
