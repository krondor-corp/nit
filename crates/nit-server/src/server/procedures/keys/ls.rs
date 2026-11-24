//! `key_ls` — the keys there are, revoked ones included.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::keys::KeyLsOutput;

use super::info;
use crate::admin;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::keys::KeyLs;

#[async_trait]
impl Procedure for KeyLs {
    fn description() -> &'static str {
        "Lists the API keys: each one's name, the start of its token, when it was last used \
         and whether it has been revoked. Tokens themselves are never listed."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<KeyLsOutput, ProcedureError> {
        ctx.owner_only("list keys")?;
        let keys = admin::keys(&ctx.state.db).await?;
        Ok(KeyLsOutput {
            keys: keys.iter().map(info).collect(),
        })
    }
}
