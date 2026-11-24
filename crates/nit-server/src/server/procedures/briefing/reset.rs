//! `briefing_reset` — go back to the briefing nit ships.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::briefing::BriefingInfo;

use super::current;
use crate::briefing;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::briefing::BriefingReset;

#[async_trait]
impl Procedure for BriefingReset {
    fn description() -> &'static str {
        "Discards the account's own briefing and goes back to the one nit ships."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<BriefingInfo, ProcedureError> {
        ctx.owner_only("reset the briefing")?;
        briefing::reset(&ctx.state.place.briefing_file)?;
        current(&ctx.state.place.briefing_file)
    }
}
