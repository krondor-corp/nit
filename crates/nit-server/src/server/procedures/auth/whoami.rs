//! `whoami` — the authenticated caller's identity and where they are
//! acting. It needs nothing beyond the resolved caller, so it is also the
//! smoke test for a transport's wiring.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::auth::whoami::{WhoAmIOutput, WorkspaceRef};

use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};
use crate::workspaces::Membership;

pub use nit_api::auth::WhoAmI;

#[async_trait]
impl Procedure for WhoAmI {
    fn description() -> &'static str {
        "Returns the authenticated caller's identity: email, name, how the call was \
         authenticated, the workspace it acts in, and every workspace the caller belongs to."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WhoAmIOutput, ProcedureError> {
        let workspaces = Membership::for_user(ctx.user.id(), &ctx.state.db)
            .await?
            .into_iter()
            .map(|m| WorkspaceRef {
                slug: m.workspace.slug().to_string(),
                name: m.workspace.name().to_string(),
                role: m.role.to_string(),
            })
            .collect();
        Ok(WhoAmIOutput {
            email: ctx.user.email().to_string(),
            name: ctx.user.name().to_string(),
            is_admin: ctx.user.is_admin(),
            via: if ctx.api_key.is_some() {
                "api_key"
            } else {
                "session"
            }
            .to_string(),
            api_key: ctx.api_key.map(|k| k.name().to_string()),
            workspace: ctx.workspace.slug().to_string(),
            workspaces,
        })
    }
}
