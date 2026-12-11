//! `repo_rm` — forget a repo.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::repos::RepoRmOutput;

use nit_core::names::RepoName;

use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::repos::RepoRm;

#[async_trait]
impl Procedure for RepoRm {
    fn description() -> &'static str {
        "Forgets a registered repo. Nothing on disk is touched. Refused while the repo has \
         workers, and for a repo the config declares: taking it out of the config forgets it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<RepoRmOutput, ProcedureError> {
        let db = &ctx.state.db;
        let name = RepoName::parse(&self.name)?;
        Repo::named(&name, db).await?.remove(db).await?;
        Ok(RepoRmOutput { name: self.name })
    }
}
