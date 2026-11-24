//! `linear_disconnect` — forget a Linear API key.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::LinearDisconnectOutput;
use nit_core::names::ConnectionName;

use crate::linear::Connection;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::linear::LinearDisconnect;

#[async_trait]
impl Procedure for LinearDisconnect {
    fn description() -> &'static str {
        "Forgets the Linear connection `name` and its key. The key itself is still valid in \
         Linear until it is revoked there."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<LinearDisconnectOutput, ProcedureError> {
        let db = &ctx.state.db;
        let name = ConnectionName::parse(&self.name)?;
        Connection::pick(Some(&name), db).await?.delete(db).await?;
        Ok(LinearDisconnectOutput { name: self.name })
    }
}
