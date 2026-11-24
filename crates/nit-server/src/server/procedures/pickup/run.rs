//! `pickup_run` — pick issues up now, as the timer would.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::pickup::{PickupRunOutput, PickupStarted};

use crate::pickup::run;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::pickup::PickupRun;

#[async_trait]
impl Procedure for PickupRun {
    fn description() -> &'static str {
        "Runs pickup now instead of waiting for its timer: starts a worker on each issue a \
         rule takes, in board order, while there is room under the cap, and moves each issue \
         to started in Linear. Returns what was started, what is waiting for room and what \
         was refused."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<PickupRunOutput, ProcedureError> {
        ctx.owner_only("run pickup")?;
        let ran = run(ctx.state).await.map_err(ProcedureError::Failed)?;
        Ok(PickupRunOutput {
            started: ran
                .started
                .into_iter()
                .map(|started| PickupStarted {
                    repo: started.repo,
                    issue: started.issue,
                    branch: started.branch,
                    agent: started.agent,
                    not_moved: started.not_moved,
                })
                .collect(),
            waiting: ran.waiting,
            failed: ran.failed,
        })
    }
}
