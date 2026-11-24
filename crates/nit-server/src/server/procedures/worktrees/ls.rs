//! `worktree_ls` — the worktrees nit tracks, and how each is doing.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::WorktreeLsOutput;

use super::info;
use crate::server::procedures::repos::resolve;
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
        // A mistyped repo is an error, not an empty list.
        let repo = match (&self.repo, &self.path) {
            (None, None) => None,
            (repo, path) => Some(resolve(ctx, repo.as_deref(), path.as_deref(), false).await?),
        };
        let mut worktrees =
            Worktree::list(db, repo.as_ref().map(|r| r.name()), self.agents).await?;
        for worktree in &mut worktrees {
            worktree.observe(db, ctx.state.mux.as_ref()).await;
        }
        Ok(WorktreeLsOutput {
            worktrees: worktrees.iter().map(info).collect(),
        })
    }
}
