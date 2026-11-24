//! `worktree_rm` — take a worktree down, and its agent with it.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::WorktreeRmOutput;

use crate::server::procedures::repos::resolve;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::spawn::remove;
use crate::worktrees::Worktree;

pub use nit_api::worktrees::WorktreeRm;

#[async_trait]
impl Procedure for WorktreeRm {
    fn description() -> &'static str {
        "Removes a worktree nit tracks: ends its agent's session and revokes its key if it has \
         them, and removes the worktree. The branch is kept. A worktree with uncommitted or \
         untracked changes is refused unless `force`."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeRmOutput, ProcedureError> {
        let repo = resolve(ctx, self.repo.as_deref(), self.path.as_deref(), false).await?;
        let worktree = Worktree::find(&ctx.state.db, repo.name(), &self.branch).await?;
        remove(ctx.state, worktree, self.force).await?;
        Ok(WorktreeRmOutput {
            repo: repo.name().to_string(),
            branch: self.branch,
        })
    }
}
