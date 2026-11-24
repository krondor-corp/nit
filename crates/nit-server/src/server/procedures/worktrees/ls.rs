//! `worktree_ls` — the worktrees nit tracks, and how each is doing.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::{WorktreeInfo, WorktreeLsOutput};

use crate::server::procedures::repos::RepoRef;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::Worktree;

pub use nit_api::worktrees::WorktreeLs;

#[async_trait]
impl Procedure for WorktreeLs {
    fn description() -> &'static str {
        "Lists the worktrees nit tracks (one repo's with `repo`; only those with an agent, the \
         workers, with `agents`): each one's branch, state (starting, ready, running, failed, \
         exited), where it is, and for a worker its agent, what the agent last reported doing \
         (working, idle, waiting on a person) and its multiplexer session. A failed one \
         carries the phase that failed and what was said."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeLsOutput, ProcedureError> {
        let db = &ctx.state.db;
        let mut worktrees = if self.repo.is_none() && self.path.is_none() {
            Worktree::ls(db).await?
        } else {
            // A mistyped repo is an error, not an empty list.
            let place = RepoRef {
                repo: self.repo.as_deref(),
                path: self.path.as_deref(),
            };
            let repo = place.resolve(ctx).await?;
            Worktree::ls_by_repo(repo.name(), db).await?
        };
        if self.agents {
            worktrees.retain(Worktree::is_worker);
        }
        for worktree in &mut worktrees {
            worktree.observe(ctx.state.mux.as_ref(), db).await;
        }
        Ok(WorktreeLsOutput {
            worktrees: worktrees.iter().map(WorktreeInfo::from).collect(),
        })
    }
}
