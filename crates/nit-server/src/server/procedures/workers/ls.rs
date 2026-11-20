//! `worker_ls` — what is running, and how it is doing.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::workers::WorkerLsOutput;

use super::info;
use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::workers::Worker;

pub use nit_api::workers::WorkerLs;

#[async_trait]
impl Procedure for WorkerLs {
    fn description() -> &'static str {
        "Lists the workspace's workers (one repo's with `repo`): each one's branch, state \
         (starting, running, failed, exited), what its agent last reported doing (working, \
         idle, waiting on a person), its worktree and its multiplexer session. A failed worker \
         carries the phase that failed and what was said."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerLsOutput, ProcedureError> {
        let db = &ctx.state.db;
        let workspace = ctx.workspace.id();
        if let Some(repo) = &self.repo {
            // A mistyped repo is an error, not an empty list.
            Repo::find(db, workspace, repo).await?;
        }
        let mut workers = Worker::list(db, workspace, self.repo.as_deref()).await?;
        for worker in &mut workers {
            worker.observe(db, ctx.state.mux.as_ref()).await;
        }
        Ok(WorkerLsOutput {
            workers: workers.iter().map(info).collect(),
        })
    }
}
