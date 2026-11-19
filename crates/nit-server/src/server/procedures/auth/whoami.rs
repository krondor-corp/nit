//! `whoami` — the key the caller used and the workspace it acts in. It
//! needs nothing beyond the resolved caller, so it is also the smoke test
//! for a transport's wiring.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::auth::whoami::WhoAmIOutput;

use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::auth::WhoAmI;

#[async_trait]
impl Procedure for WhoAmI {
    fn description() -> &'static str {
        "Returns which API key this call used (its name and the start of its token) and \
         the workspace that key acts in."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WhoAmIOutput, ProcedureError> {
        Ok(WhoAmIOutput {
            workspace: ctx.workspace.slug().to_string(),
            workspace_name: ctx.workspace.name().to_string(),
            api_key: ctx.api_key.name().to_string(),
            key_prefix: ctx.api_key.prefix().to_string(),
        })
    }
}
