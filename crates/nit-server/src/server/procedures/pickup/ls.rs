//! `pickup_ls` — what pickup would do, changing nothing.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::pickup::{PickupDecision, PickupIssue, PickupLsOutput, PickupRepo};

use super::rule_infos;
use crate::pickup::{Considered, Decision, Survey};
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::pickup::PickupLs;

impl From<Considered> for PickupIssue {
    fn from(considered: Considered) -> Self {
        let decision = match considered.decision {
            Decision::Take { rule, agent, .. } => PickupDecision::Take {
                rule,
                agent: agent.to_string(),
            },
            Decision::Blocked(by) => PickupDecision::Blocked {
                blocked_by: by.iter().map(ToString::to_string).collect(),
            },
            Decision::Tracked(branch) => PickupDecision::Tracked {
                branch: branch.to_string(),
            },
            Decision::NoRule => PickupDecision::NoRule,
            Decision::NotUnstarted => PickupDecision::NotUnstarted,
        };
        PickupIssue {
            identifier: considered.issue.id.to_string(),
            title: considered.issue.title,
            state: considered.issue.state,
            kind: considered.issue.state_type,
            decision,
        }
    }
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
        let survey = Survey::take(ctx.state)
            .await
            .map_err(ProcedureError::Failed)?;
        let config = ctx.state.config().await.ok();
        Ok(PickupLsOutput {
            max_workers: survey.max_workers,
            active: survey.active,
            repos: survey
                .repos
                .into_iter()
                .map(|repo| PickupRepo {
                    states: Vec::new(),
                    rules: rule_infos(
                        config
                            .as_ref()
                            .and_then(|c| c.pickup().repos.get(&repo.repo)),
                    ),
                    repo: repo.repo.to_string(),
                    error: repo.error,
                    issues: repo.issues.into_iter().map(PickupIssue::from).collect(),
                })
                .collect(),
        })
    }
}
