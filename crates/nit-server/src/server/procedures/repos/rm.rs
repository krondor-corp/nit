//! `repo_rm` — forget a repo.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::repos::RepoRmOutput;

use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::repos::RepoRm;

#[async_trait]
impl Procedure for RepoRm {
    fn description() -> &'static str {
        "Forgets a registered repo. Nothing on disk is touched. Refused while the repo has \
         workers."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<RepoRmOutput, ProcedureError> {
        let repo = Repo::remove(&ctx.state.db, ctx.workspace.id(), &self.name).await?;
        Ok(RepoRmOutput {
            name: repo.name().to_string(),
        })
    }
}
