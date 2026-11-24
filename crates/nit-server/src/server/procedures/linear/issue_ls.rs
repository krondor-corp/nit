//! `issue_ls` — a team's issues in Linear.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::IssueLsOutput;
use nit_core::names::{ConnectionName, TeamKey};

use super::Found;
use crate::linear::{Connection, IssueFilter};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::linear::IssueLs;

#[async_trait]
impl Procedure for IssueLs {
    fn description() -> &'static str {
        "Lists a Linear team's issues, narrowed by project, labels (all of them), kind of \
         state (unstarted, started, …) and whether they are assigned to the connection's own \
         user. Each comes with what blocks it; use issue_get for one issue's documents."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<IssueLsOutput, ProcedureError> {
        let named = self
            .connection
            .as_deref()
            .map(ConnectionName::parse)
            .transpose()?;
        let connection = Connection::pick(named.as_ref(), &ctx.state.db).await?;
        let wanted = IssueFilter {
            projects: self.projects,
            labels: self.labels,
            state_types: self.states,
            mine: self.mine,
            ..IssueFilter::team(TeamKey::parse(&self.team)?)
        };
        let issues = connection
            .open(&ctx.state.environment.linear_url)
            .issues(&wanted)
            .await?;
        Ok(IssueLsOutput {
            issues: issues
                .into_iter()
                .map(|issue| Found::info(issue, Vec::new()))
                .collect(),
        })
    }
}
