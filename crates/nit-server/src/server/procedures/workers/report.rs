//! `worker_report` — an agent's hook saying what it is doing.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::workers::WorkerReportOutput;

use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::workers::Worker;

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
        let mut worker = Worker::find_by_id(db, ctx.workspace.id(), &self.worker).await?;
        worker.report(db, self.activity).await?;
        Ok(WorkerReportOutput {
            activity: self.activity,
        })
    }
}
