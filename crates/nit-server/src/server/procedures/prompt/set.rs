//! `prompt_set` — replace the system prompt with the account's own.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::prompt::PromptInfo;

use super::info;
use crate::server::procedures::revision::Revision;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::system_prompt::SystemPrompt;

pub use nit_api::prompt::PromptSet;

#[async_trait]
impl Procedure for PromptSet {
    fn description() -> &'static str {
        "Replaces the system prompt every worker's agent is given with `text`. A template that \
         names a placeholder nit cannot fill in is refused. Workers already running keep the \
         system prompt they started with."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<PromptInfo, ProcedureError> {
        let path = &ctx.state.place.system_prompt_file;
        if let Some(read) = &self.expect_revision {
            let now = SystemPrompt::load(path)?;
            if !Revision::of(now.text()).is(read) {
                return Err(ProcedureError::Failed(
                    "the system prompt changed since it was read: read it again".to_string(),
                ));
            }
        }
        Ok(info(&SystemPrompt::save(path, &self.text)?, path))
    }
}
