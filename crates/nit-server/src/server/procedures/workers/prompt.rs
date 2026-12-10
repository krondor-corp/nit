//! `worker_prompt` — the system prompt a worker's session was started
//! with.

use async_trait::async_trait;
use serde_json::Value;
use uuid::Uuid;

use nit_api::workers::WorkerPromptOutput;

use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::{Worktree, WorktreeError};

pub use nit_api::workers::WorkerPrompt;

#[async_trait]
impl Procedure for WorkerPrompt {
    fn description() -> &'static str {
        "Says the system prompt a worker's session was started with. Called by the hook of a \
         harness that cannot be told it on its command line (`nit hook started`), not by hand."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerPromptOutput, ProcedureError> {
        let id = Uuid::parse_str(&self.worker).map_err(|_| {
            ProcedureError::InvalidParams(format!("worker: `{}` is not an id", self.worker))
        })?;
        let worker = Worktree::find_by_id(id, &ctx.state.db)
            .await?
            .ok_or(WorktreeError::UnknownId(id))?;
        let state = ctx.state.clone();
        let prompt = ProcedureError::blocking(move || {
            worker.system_prompt(&state).map_err(ProcedureError::failed)
        })
        .await?;
        Ok(WorkerPromptOutput { prompt })
    }
}
