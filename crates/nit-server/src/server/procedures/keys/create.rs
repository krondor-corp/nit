//! `key_create` — mint a key for a caller that is not the account.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::keys::KeyCreated;

use super::info;
use crate::admin;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::keys::KeyCreate;

#[async_trait]
impl Procedure for KeyCreate {
    fn description() -> &'static str {
        "Mints an API key for a caller other than the account nit runs as (another machine, \
         say) and returns its token. The token is shown this once and cannot be read back."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<KeyCreated, ProcedureError> {
        ctx.owner_only("mint a key")?;
        let (key, token) = admin::create_key(&ctx.state.db, &self.name).await?;
        Ok(KeyCreated {
            token,
            key: info(&key),
        })
    }
}
