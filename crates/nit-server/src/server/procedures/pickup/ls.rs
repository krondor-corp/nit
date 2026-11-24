//! `pickup_ls` — what pickup would do, changing nothing.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::pickup::{PickupIssue, PickupLsOutput, PickupRepo};

use crate::pickup::{survey, Considered, Decision};
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::pickup::PickupLs;

fn issue(considered: Considered) -> PickupIssue {
    let mut out = PickupIssue {
        identifier: considered.issue.identifier,
        title: considered.issue.title,
        decision: String::new(),
        rule: None,
        agent: None,
        blocked_by: Vec::new(),
        branch: None,
    };
    match considered.decision {
        Decision::Take { rule, agent } => {
            out.decision = "take".to_string();
            out.rule = Some(rule);
            out.agent = Some(agent);
        }
        Decision::Blocked(by) => {
            out.decision = "blocked".to_string();
            out.blocked_by = by;
        }
        Decision::Tracked(branch) => {
            out.decision = "tracked".to_string();
            out.branch = Some(branch);
        }
        Decision::NoRule => out.decision = "no_rule".to_string(),
    }
    out
}

#[async_trait]
impl Procedure for PickupLs {
    fn description() -> &'static str {
        "Shows what pickup would do, without doing it: for each repo that has pickup rules, its \
         unstarted Linear issues in board order, and for each whether a rule takes it (which \
         rule, for which agent), it is blocked, nit already tracks a worktree for it, or no \
         rule matches. Also the cap on picked-up workers and how many are running."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<PickupLsOutput, ProcedureError> {
        let survey = survey(ctx.state).await.map_err(ProcedureError::Failed)?;
        Ok(PickupLsOutput {
            max_workers: survey.max_workers,
            active: survey.active,
            repos: survey
                .repos
                .into_iter()
                .map(|repo| PickupRepo {
                    repo: repo.repo,
                    error: repo.error,
                    issues: repo.issues.into_iter().map(issue).collect(),
                })
                .collect(),
        })
    }
}
