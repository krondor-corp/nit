//! `worker_rm` — take a worker down.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::workers::WorkerRmOutput;

use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::workers::spawn::remove;
use crate::workers::Worker;

pub use nit_api::workers::WorkerRm;

#[async_trait]
impl Procedure for WorkerRm {
    fn description() -> &'static str {
        "Removes a worker: ends its session, removes its worktree and revokes its key. The \
         branch is kept. A worktree with uncommitted or untracked changes is refused unless \
         `force`."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerRmOutput, ProcedureError> {
        let worker =
            Worker::find(&ctx.state.db, ctx.workspace.id(), &self.repo, &self.branch).await?;
        remove(ctx.state, worker, self.force).await?;
        Ok(WorkerRmOutput {
            repo: self.repo,
            branch: self.branch,
        })
    }
}
