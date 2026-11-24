//! `whoami` — who the server takes the caller to be. It needs nothing
//! beyond the resolved caller, so it is also the smoke test for a
//! transport's wiring.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::auth::whoami::WhoAmIOutput;

use crate::auth::Caller;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::auth::WhoAmI;

#[async_trait]
impl Procedure for WhoAmI {
    fn description() -> &'static str {
        "Returns who this call is from: `owner` for the account nit runs as, or `key` with the \
         name and the start of the API key that was used."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WhoAmIOutput, ProcedureError> {
        Ok(match ctx.caller {
            Caller::Owner => WhoAmIOutput {
                caller: "owner".to_string(),
                api_key: None,
                key_prefix: None,
            },
            Caller::Key(key) => WhoAmIOutput {
                caller: "key".to_string(),
                api_key: Some(key.name().to_string()),
                key_prefix: Some(key.prefix().to_string()),
            },
        })
    }
}
