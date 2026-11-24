//! `agent_config` — the text of `agents.toml`, to be edited.

use std::fs;
use std::io::ErrorKind;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::agents::AgentConfigOutput;
use nit_core::agents::TEMPLATE;

use super::{blocking, failed, revision};
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::agents::AgentConfig;

#[async_trait]
impl Procedure for AgentConfig {
    fn description() -> &'static str {
        "Returns the text of the machine's agents.toml (harnesses and agents), or a commented \
         starting point when there is none, with a revision to give agent_configure."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<AgentConfigOutput, ProcedureError> {
        ctx.owner_only("read the agent config")?;
        let path = ctx.state.place.agents_file.clone();
        blocking(move || {
            let on_disk = match fs::read_to_string(&path) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == ErrorKind::NotFound => None,
                Err(e) => return Err(failed(format!("{}: {e}", path.display()))),
            };
            Ok(AgentConfigOutput {
                path: path.display().to_string(),
                revision: revision(on_disk.as_deref().unwrap_or_default()),
                toml: on_disk.unwrap_or_else(|| TEMPLATE.to_string()),
            })
        })
        .await
    }
}
