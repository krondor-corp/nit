//! `repo_issues` — a repo's open issues, and what pickup would do with
//! each: what a person picks from to start one.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::pickup::{PickupIssue, PickupRepo, StateInfo};
use nit_core::names::RepoName;

use crate::pickup::Surveyed;
use crate::repos::Repo;
use crate::server::procedures::pickup::rule_infos;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::repos::RepoIssues;

#[async_trait]
impl Procedure for RepoIssues {
    fn description() -> &'static str {
        "Lists a repo's open Linear issues (triage, backlog, unstarted and started), from the \
         team and project its config names, in board order. Each says what pickup would do \
         with it: a rule takes it (which, for which agent), it is blocked, nit already tracks \
         a worktree for it, no rule matches, or it is not unstarted and so never picked up. \
         A repo Linear can't be read for says why in `error`."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<PickupRepo, ProcedureError> {
        let name = RepoName::parse(&self.repo)?;
        Repo::named(&name, &ctx.state.db).await?;
        let board = Surveyed::board(&name, ctx.state).await;
        let config = ctx.state.config().await.ok();
        let repo = config.as_ref().and_then(|c| c.pickup().repos.get(&name));
        let rules = rule_infos(repo);
        // What a new issue can be filed in; none when Linear can't say.
        let mut states = Vec::new();
        if let (Some(team), Ok(linear)) =
            (repo.and_then(|r| r.team.clone()), ctx.state.linear().await)
        {
            if let Ok(found) = linear.states(&team).await {
                states = found
                    .into_iter()
                    .map(|state| StateInfo {
                        name: state.name,
                        kind: state.kind,
                    })
                    .collect();
            }
        }
        Ok(PickupRepo {
            repo: board.repo.to_string(),
            error: board.error,
            issues: board.issues.into_iter().map(PickupIssue::from).collect(),
            rules,
            states,
        })
    }
}
