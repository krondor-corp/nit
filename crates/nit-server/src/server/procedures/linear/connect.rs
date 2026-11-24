//! `linear_connect` — give nit a Linear API key.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::ConnectionInfo;
use nit_core::names::ConnectionName;

use crate::linear::{Connection, Linear};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::linear::LinearConnect;

#[async_trait]
impl Procedure for LinearConnect {
    fn description() -> &'static str {
        "Keeps a Linear API key as the connection `name`, after checking that Linear accepts \
         it, and says whose key it is. A connection of that name is replaced. A key reaches \
         one Linear workspace; an account can have several connections."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ConnectionInfo, ProcedureError> {
        let name = ConnectionName::parse(&self.name)?;
        let key = self.api_key.trim();
        // Nothing is kept until Linear has accepted the key.
        let account = Linear::new(&ctx.state.environment.linear_url, key)
            .viewer()
            .await?;
        let connection = Connection::save(&name, key, &ctx.state.db).await?;
        let who = match account.email {
            Some(email) => format!("{} <{email}>", account.name),
            None => account.name,
        };
        Ok(ConnectionInfo {
            account: Some(who),
            ..ConnectionInfo::from(&connection)
        })
    }
}
