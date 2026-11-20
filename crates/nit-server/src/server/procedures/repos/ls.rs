//! `repo_ls` — the repos work can be spawned in.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::repos::RepoLsOutput;

use super::info;
use crate::repos::Repo;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::repos::RepoLs;

#[async_trait]
impl Procedure for RepoLs {
    fn description() -> &'static str {
        "Lists the workspace's repos: each one's name and where its checkout is on the server's \
         machine. A repo's name is what worker_spawn and worker_ls take."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<RepoLsOutput, ProcedureError> {
        let repos = Repo::list(&ctx.state.db, ctx.workspace.id())
            .await?
            .iter()
            .map(info)
            .collect();
        Ok(RepoLsOutput { repos })
    }
}
