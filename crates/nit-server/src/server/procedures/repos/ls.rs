//! `repo_ls` — the repos work can be spawned in, and how each repo the
//! config declares stands.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::repos::{DeclaredRepo, RepoInfo, RepoLsOutput, Standing as WireStanding};

use crate::repos::{Repo, Standing};
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::repos::RepoLs;

#[async_trait]
impl Procedure for RepoLs {
    fn description() -> &'static str {
        "Lists the registered repos: each one's name and where its checkout is on the server's \
         machine, with its origin if the config declares it. A repo's name is what \
         repo_issues, issue_new and worktree_ls take. Then the repos the config declares that \
         are not registered: being cloned, or refused and why."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<RepoLsOutput, ProcedureError> {
        let registered = Repo::ls(&ctx.state.db).await?;
        // A config that does not read declares nothing to show.
        let config = ctx.state.config().await.ok();
        let declared: Vec<_> = config.iter().flat_map(|c| c.declared()).collect();
        let standing = |name| ctx.state.declared.standing(name);
        let repos = registered
            .iter()
            .map(|repo| {
                let origin = declared
                    .iter()
                    .find(|(name, _, _)| *name == repo.name())
                    .map(|(_, origin, _)| origin.to_string());
                let trouble = match standing(repo.name()) {
                    Some(Standing::Troubled(why)) => Some(why),
                    _ => None,
                };
                RepoInfo {
                    origin,
                    trouble,
                    ..RepoInfo::from(repo)
                }
            })
            .collect();
        let declared = declared
            .iter()
            .filter(|(name, _, _)| !registered.iter().any(|repo| repo.name() == *name))
            .map(|(name, origin, path)| DeclaredRepo {
                name: name.to_string(),
                origin: origin.to_string(),
                path: path.display().to_string(),
                standing: match standing(name) {
                    Some(Standing::Cloning) => WireStanding::Cloning,
                    Some(Standing::Refused(why) | Standing::Troubled(why)) => {
                        WireStanding::Refused { why }
                    }
                    // Not looked at since it was declared, or since it
                    // was registered and then forgotten by hand.
                    Some(Standing::Here) | None => WireStanding::Waiting,
                },
            })
            .collect();
        Ok(RepoLsOutput { repos, declared })
    }
}
