//! `prompt_reset` — go back to the system prompt nit ships.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::prompt::PromptInfo;

use super::info;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};
use crate::system_prompt::SystemPrompt;

pub use nit_api::prompt::PromptReset;

#[async_trait]
impl Procedure for PromptReset {
    fn description() -> &'static str {
        "Discards the account's own system prompt and goes back to the one nit ships."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<PromptInfo, ProcedureError> {
        let path = &ctx.state.place.system_prompt_file;
        Ok(info(&SystemPrompt::reset(path)?, path))
    }
}
