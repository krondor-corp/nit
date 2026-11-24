//! `briefing_get` — what every worker's agent is told first.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::briefing::BriefingInfo;

use super::current;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::briefing::BriefingGet;

#[async_trait]
impl Procedure for BriefingGet {
    fn description() -> &'static str {
        "Returns the briefing nit adds to the system prompt of every worker's agent: where it \
         is working, what it can call and how to proceed. It is a template; {repo}, {branch}, \
         {worktree} and {issue} are filled in for each worker."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<BriefingInfo, ProcedureError> {
        current(&ctx.state.place.briefing_file)
    }
}
