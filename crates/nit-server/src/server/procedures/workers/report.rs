//! `worker_report` — an agent's hook saying what it is doing.

use async_trait::async_trait;
use serde_json::Value;
use uuid::Uuid;

use nit_api::workers::WorkerReportOutput;

use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::{Worktree, WorktreeError};

pub use nit_api::workers::WorkerReport;

#[async_trait]
impl Procedure for WorkerReport {
    fn description() -> &'static str {
        "Records what a worker's agent is doing: working, idle, or waiting on a person. Called \
         by the agent's hooks (`nit hook`), not by hand."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerReportOutput, ProcedureError> {
        let db = &ctx.state.db;
        let id = Uuid::parse_str(&self.worker).map_err(|_| {
            ProcedureError::InvalidParams(format!("worker: `{}` is not an id", self.worker))
        })?;
        let mut worker = Worktree::find_by_id(id, db)
            .await?
            .ok_or(WorktreeError::UnknownId(id))?;
        worker.report(self.activity, db).await?;
        Ok(WorkerReportOutput {
            activity: self.activity,
        })
    }
}
