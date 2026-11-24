//! `prompt_get` — what every worker's agent is told first.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::prompt::PromptInfo;

use super::info;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};
use crate::system_prompt::SystemPrompt;

pub use nit_api::prompt::PromptGet;

#[async_trait]
impl Procedure for PromptGet {
    fn description() -> &'static str {
        "Returns the system prompt nit adds to the system prompt of every worker's agent: where it \
         is working, what it can call and how to proceed. It is a template; {repo}, {branch}, \
         {worktree} and {issue} are filled in for each worker."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<PromptInfo, ProcedureError> {
        let path = &ctx.state.place.system_prompt_file;
        Ok(info(&SystemPrompt::load(path)?, path))
    }
}
