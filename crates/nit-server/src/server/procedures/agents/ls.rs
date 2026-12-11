//! `agent_ls` — what a worker can run on this machine.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::agents::AgentLsOutput;

use super::{listing, load};
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::agents::AgentLs;

#[async_trait]
impl Procedure for AgentLs {
    fn description() -> &'static str {
        "Lists the harnesses installed on the daemon's machine (each one's version, whether nit \
         can use it, and whether nit's hooks are in its settings) and the agents made of them. \
         An agent's name is what a worker runs with; one is the default."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<AgentLsOutput, ProcedureError> {
        let paths = ctx.state.paths.clone();
        ProcedureError::blocking(move || listing(&load(&paths.config_file())?, &paths)).await
    }
}
