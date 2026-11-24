//! `issue_get` — one Linear issue, with the documents it links to.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::IssueInfo;

use super::{find_issue, issue_info};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::linear::IssueGet;

#[async_trait]
impl Procedure for IssueGet {
    fn description() -> &'static str {
        "Returns a Linear issue: its title, description, state, labels, what blocks it, and \
         the full text of the Linear documents attached to it or linked from its description. \
         `issue` is an id like KRO-12, or a branch name that contains one."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<IssueInfo, ProcedureError> {
        let (issue, documents) = find_issue(ctx, &self.issue, self.connection.as_deref()).await?;
        Ok(issue_info(issue, documents))
    }
}
