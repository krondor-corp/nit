//! `briefing_set` — replace the briefing with the account's own.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::briefing::BriefingInfo;

use super::current;
use crate::briefing;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::briefing::BriefingSet;

#[async_trait]
impl Procedure for BriefingSet {
    fn description() -> &'static str {
        "Replaces the briefing every worker's agent is given with `text`. A template that \
         names a placeholder nit cannot fill in is refused. Workers already running keep the \
         briefing they started with."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<BriefingInfo, ProcedureError> {
        ctx.owner_only("change the briefing")?;
        let path = &ctx.state.place.briefing_file;
        if let Some(expected) = &self.expect_revision {
            if &current(path)?.revision != expected {
                return Err(ProcedureError::Failed(
                    "the briefing changed since it was read: read it again".to_string(),
                ));
            }
        }
        briefing::save(path, &self.text)?;
        current(path)
    }
}
