//! `key_revoke` — stop a key working.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::keys::KeyInfo;

use super::info;
use crate::admin;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::keys::KeyRevoke;

#[async_trait]
impl Procedure for KeyRevoke {
    fn description() -> &'static str {
        "Revokes the one live API key whose token starts with `prefix`. It stops working at \
         once and stays in the list, marked."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<KeyInfo, ProcedureError> {
        ctx.owner_only("revoke a key")?;
        let key = admin::revoke_key(&ctx.state.db, &self.prefix).await?;
        Ok(info(&key))
    }
}
