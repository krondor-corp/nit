//! `worker_steps` — what a worker's agent did, step by step.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::workers::{StepInfo, WorkerStepsOutput, MAX_STEPS};
use nit_core::names::{Branch, RepoName};

use crate::server::procedures::{input_schema_of, timestamp, Ctx, Procedure, ProcedureError};
use crate::steps::Step;

pub use nit_api::workers::WorkerSteps;

/// How many steps a read gives when it doesn't say.
const DEFAULT_STEPS: u32 = 50;

#[async_trait]
impl Procedure for WorkerSteps {
    fn description() -> &'static str {
        "Reads what a worker's agent did, step by step, whole: each prompt, tool call (its input \
         and output) and stop, oldest first. The newest, or those after one already read \
         (`after`, its `seq`). Kept for good: a worker's steps are found by its repo and \
         branch after its worktree is gone."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerStepsOutput, ProcedureError> {
        let repo = RepoName::parse(&self.repo)?;
        let branch = Branch::parse(&self.branch)?;
        let limit = self.limit.unwrap_or(DEFAULT_STEPS).clamp(1, MAX_STEPS);
        let steps = Step::ls(&repo, &branch, self.after, limit, &ctx.state.db)
            .await
            .map_err(ProcedureError::internal)?;
        Ok(WorkerStepsOutput {
            steps: steps.iter().map(StepInfo::from).collect(),
        })
    }
}

impl From<&Step> for StepInfo {
    fn from(step: &Step) -> Self {
        StepInfo {
            seq: step.seq(),
            at: timestamp(&step.at()),
            ended_at: step.ended_at().as_ref().map(timestamp),
            step: step.step(),
            input_size: step.input_size(),
            output_size: step.output_size(),
        }
    }
}
