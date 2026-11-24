//! `prompt_set` — replace the system prompt with the account's own.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::prompt::PromptInfo;

use super::current;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::system_prompt;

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
        ctx.owner_only("change the system prompt")?;
        let path = &ctx.state.place.system_prompt_file;
        if let Some(expected) = &self.expect_revision {
            if &current(path)?.revision != expected {
                return Err(ProcedureError::Failed(
                    "the system prompt changed since it was read: read it again".to_string(),
                ));
            }
        }
        system_prompt::save(path, &self.text)?;
        current(path)
    }
}
