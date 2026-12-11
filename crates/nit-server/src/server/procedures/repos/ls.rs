//! `repo_ls` — the repos work can be spawned in.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::repos::{RepoInfo, RepoLsOutput};

use crate::repos::Repo;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::repos::RepoLs;

#[async_trait]
impl Procedure for RepoLs {
    fn description() -> &'static str {
        "Lists the registered repos: each one's name and where its checkout is on the server's \
         machine. A repo's name is what repo_issues, issue_new and worktree_ls take."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<RepoLsOutput, ProcedureError> {
        let repos = Repo::ls(&ctx.state.db).await?;
        let repos = repos.iter().map(RepoInfo::from).collect();
        Ok(RepoLsOutput { repos })
    }
}
