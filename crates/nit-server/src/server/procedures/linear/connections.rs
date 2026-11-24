//! `linear_ls` — the Linear connections nit has.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::LinearLsOutput;

use super::connection_info;
use crate::linear::Connection;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::linear::LinearLs;

#[async_trait]
impl Procedure for LinearLs {
    fn description() -> &'static str {
        "Lists the Linear connections nit holds, by name. Keys are never listed."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<LinearLsOutput, ProcedureError> {
        let connections = Connection::list(&ctx.state.db).await?;
        Ok(LinearLsOutput {
            connections: connections
                .iter()
                .map(|connection| connection_info(connection, None))
                .collect(),
        })
    }
}
