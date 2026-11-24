//! `worker_send` — type into a worker's session.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::workers::WorkerSendOutput;
use nit_api::worktrees::WorktreeState;

use super::state_name;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::Worktree;

pub use nit_api::workers::WorkerSend;

#[async_trait]
impl Procedure for WorkerSend {
    fn description() -> &'static str {
        "Types `text` into a running worker's session and presses Enter: a message to its \
         agent. It is typed at once, whatever the agent is doing."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerSendOutput, ProcedureError> {
        let db = &ctx.state.db;
        let mux = ctx.state.mux.as_ref();
        let mut worker = Worktree::find(db, &self.repo, &self.branch).await?;
        worker.observe(db, mux).await;
        let session = match (worker.state(), worker.session()) {
            (WorktreeState::Running, Some(session)) if worker.mux() == Some(mux.name()) => session,
            (state, _) => {
                return Err(ProcedureError::Failed(format!(
                    "`{}` has no session to type into: it is {}",
                    self.branch,
                    state_name(state)
                )))
            }
        };
        mux.send(session, &self.text)
            .await
            .map_err(|e| ProcedureError::Failed(e.to_string()))?;
        Ok(WorkerSendOutput {
            session: session.to_string(),
        })
    }
}
