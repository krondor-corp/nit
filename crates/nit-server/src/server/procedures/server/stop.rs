//! `server_stop` — ask the daemon to stop. Workers' sessions are not the
//! daemon's processes and carry on.

use std::process;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::server::stop::ServerStopOutput;

use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::server::ServerStop;

#[async_trait]
impl Procedure for ServerStop {
    fn description() -> &'static str {
        "Stops the nit daemon. Only the account it runs as may ask. Workers' sessions keep \
         running; they are not tracked again until a daemon is started."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ServerStopOutput, ProcedureError> {
        ctx.owner_only("stop the daemon")?;
        ctx.state.stop.notify_one();
        Ok(ServerStopOutput { pid: process::id() })
    }
}
