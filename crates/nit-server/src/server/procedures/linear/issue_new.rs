//! `issue_new` — file a Linear issue for a repo, for one of its pickup
//! rules or none.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::{IssueNewOutput, StateType};
use nit_core::config::{Assign, Candidate, Meets, Person, Priority};
use nit_core::names::RepoName;

use crate::linear::NewIssue;
use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::tasks::PickUp;

pub use nit_api::linear::IssueNew;

#[async_trait]
impl Procedure for IssueNew {
    fn description() -> &'static str {
        "Files a Linear issue for a repo, in the team and project its config names, unstarted. \
         Name one of the repo's pickup rules (`rule`, counting from 1, as repo_issues lists \
         them) and it is filed with what that rule takes (its labels, assignee and priority; \
         a label Linear hasn't got is made), so the rule's agent starts on it: pickup looks at \
         once. Leave `rule` out for an issue no rule is asked to take."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<IssueNewOutput, ProcedureError> {
        let name = RepoName::parse(&self.repo)?;
        Repo::named(&name, &ctx.state.db).await?;
        if self.title.trim().is_empty() {
            return Err(ProcedureError::InvalidParams(
                "title: it has none".to_string(),
            ));
        }
        let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
        let Some(repo) = config.pickup().repos.get(&name).cloned() else {
            return Err(ProcedureError::failed(format!(
                "repos.{name} in the config names no Linear team: `nit config edit`"
            )));
        };
        let Some(team) = repo.team.clone() else {
            return Err(ProcedureError::failed(format!(
                "repos.{name} has no Linear `team`"
            )));
        };
        let meets = match self.rule {
            Some(n) => {
                let rule = repo.pickup.get(n.wrapping_sub(1)).ok_or_else(|| {
                    ProcedureError::InvalidParams(format!(
                        "rule: {name} has {} pickup rules, not {n}",
                        repo.pickup.len()
                    ))
                })?;
                rule.to_meet(self.alternative).map_err(|why| {
                    ProcedureError::InvalidParams(format!("rule {n} can't be met: {why}"))
                })?
            }
            None => Meets {
                labels: Vec::new(),
                assignee: Assign::Nobody,
                priority: Priority::None,
            },
        };
        let linear = ctx.state.linear().await?;
        let me = linear.viewer().await?;
        // Pickup takes an issue with the first rule that matches: an
        // earlier one would take it from the rule it is for.
        let assignee = match &meets.assignee {
            Assign::Nobody => None,
            Assign::Me => Some(Person {
                id: me.id.clone(),
                name: me.name.clone(),
                email: me.email.clone(),
            }),
            Assign::Person(who) => Some(Person {
                id: String::new(),
                name: who.clone(),
                email: Some(who.clone()),
            }),
        };
        let candidate = Candidate {
            labels: &meets.labels,
            priority: meets.priority,
            assignee: assignee.as_ref(),
            me: &me.id,
        };
        // Pickup takes only what is unstarted.
        let unstarted = match &self.state {
            None => true,
            Some(name) => {
                let states = linear.states(&team).await?;
                let state = states
                    .iter()
                    .find(|state| state.name.eq_ignore_ascii_case(name))
                    .ok_or_else(|| {
                        ProcedureError::InvalidParams(format!(
                            "state: the team {team} has no open state `{name}`"
                        ))
                    })?;
                state.r#type == StateType::Unstarted
            }
        };
        if let (Some(n), false) = (self.rule, unstarted) {
            return Err(ProcedureError::InvalidParams(format!(
                "rule {n}: pickup only takes an unstarted issue, and `{}` isn't one",
                self.state.as_deref().unwrap_or_default()
            )));
        }
        let taken = repo.rule_for(&candidate).filter(|_| unstarted);
        if let (Some(wanted), Some((first, _))) = (self.rule, &taken) {
            if *first != wanted {
                return Err(ProcedureError::failed(format!(
                    "rule {first} comes first and would take it from rule {wanted}: \
                     its conditions overlap"
                )));
            }
        }
        let filed = linear
            .file(&NewIssue {
                team,
                project: repo.project.clone(),
                title: self.title.trim().to_string(),
                description: self.description,
                state: self.state,
                labels: meets.labels,
                assignee: meets.assignee,
                priority: meets.priority,
            })
            .await?;
        if taken.is_some() {
            ctx.state
                .tasks
                .push(PickUp {})
                .await
                .map_err(ProcedureError::internal)?;
        }
        Ok(IssueNewOutput {
            identifier: filed.identifier,
            url: filed.url,
            rule: taken.as_ref().map(|(n, _)| *n),
            agent: taken.map(|(_, rule)| rule.agent.to_string()),
        })
    }
}
