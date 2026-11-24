//! `agent_configure` — replace `agents.toml`, if the new one reads.

use std::fs;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::agents::AgentLsOutput;
use nit_core::Agents;

use super::{blocking, failed, listing, revision};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::agents::AgentConfigure;

#[async_trait]
impl Procedure for AgentConfigure {
    fn description() -> &'static str {
        "Replaces the machine's agents.toml with `toml`, after checking it whole: a mistake is \
         refused and nothing changes. Pass the `expect_revision` agent_config gave so that a \
         change made in the meantime is refused too. Returns what agent_ls would."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<AgentLsOutput, ProcedureError> {
        ctx.owner_only("change the agent config")?;
        let path = ctx.state.place.agents_file.clone();
        blocking(move || {
            if let Some(expected) = &self.expect_revision {
                let on_disk = fs::read_to_string(&path).unwrap_or_default();
                if &revision(&on_disk) != expected {
                    return Err(failed(format!(
                        "{} changed since it was read: read it again",
                        path.display()
                    )));
                }
            }
            let agents = Agents::save(&path, &self.toml).map_err(failed)?;
            listing(&agents)
        })
        .await
    }
}
