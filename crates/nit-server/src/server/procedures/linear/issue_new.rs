//! `issue_new` — file a Linear issue for a repo, for one of its pickup
//! rules or none.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::{IssueNewOutput, IssueState};
use nit_core::config::{Assign, Candidate, Meets, Person, Priority};
use nit_core::names::{RepoName, RuleName};

use super::{blockers, from_wire};
use crate::linear::NewIssue;
use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::tasks::PickUp;

pub use nit_api::linear::IssueNew;

#[async_trait]
impl Procedure for IssueNew {
    fn description() -> &'static str {
        "Files a Linear issue for a repo, in the team and project its config names, unstarted. \
         `assignee` is `me` (whoever the key of the repo's Linear profile is) or one user's email or name, \
         bot users included; `labels` must each be one Linear has; `priority` is none, low, \
         medium, high or urgent. A wrong one is refused and nothing is filed. \
         Name one of the repo's pickup rules (`rule`, by the name repo_issues lists it by) \
         and it is filed with what that rule takes (its labels, assignee and priority; \
         a label of the rule's that Linear hasn't got is made), so the rule's agent starts on \
         it: pickup looks at once. `labels` add to the rule's; `assignee` and `priority` \
         replace its own. Leave `rule` out for an issue no rule is asked to take. \
         `blocked_by` names the issues that block it (`KRO-12`): each must be one Linear has, \
         or nothing is filed; pickup leaves it until they are all done."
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
        let wanted = self.rule.as_deref().map(RuleName::parse).transpose()?;
        let rule = match &wanted {
            Some(n) => {
                let attached = repo.rule(n).ok_or_else(|| {
                    let names: Vec<&str> = repo.pickup.iter().map(|a| a.name.as_str()).collect();
                    ProcedureError::InvalidParams(match names.is_empty() {
                        true => format!("rule: {name} has no pickup rules"),
                        false => format!(
                            "rule: {name} has no pickup rule `{n}`: it has {}",
                            names.join(", ")
                        ),
                    })
                })?;
                attached.rule.to_meet(self.alternative).map_err(|why| {
                    ProcedureError::InvalidParams(format!("rule {n} can't be met: {why}"))
                })?
            }
            None => Meets {
                labels: Vec::new(),
                assignee: Assign::Nobody,
                priority: Priority::None,
            },
        };
        let mut labels = Vec::new();
        for label in &self.labels {
            let label = label.trim();
            if label.is_empty() {
                return Err(ProcedureError::InvalidParams(
                    "labels: one is blank".to_string(),
                ));
            }
            labels.push(label.to_string());
        }
        let assign = match self.assignee.as_deref().map(str::trim) {
            None => rule.assignee,
            Some("") => {
                return Err(ProcedureError::InvalidParams(
                    "assignee: it is blank".to_string(),
                ))
            }
            Some("me") => Assign::Me,
            Some(who) => Assign::Person(who.to_string()),
        };
        let priority = self.priority.map_or(rule.priority, from_wire);
        let linear = ctx.state.linear_for_repo(&name).await?;
        let blocked_by = blockers("blocked_by", &self.blocked_by, None, &linear).await?;
        let me = linear.viewer().await?;
        let assignee = match assign {
            Assign::Nobody => None,
            Assign::Me => Some(me.clone()),
            Assign::Person(who) => Some(linear.user(&who).await?),
        }
        .map(|user| Person {
            id: user.id,
            name: user.name,
            email: user.email,
        });
        // What pickup will see: the rule's labels and those named.
        let mut all_labels = rule.labels.clone();
        all_labels.extend(labels.iter().cloned());
        // Pickup takes an issue with the first rule that matches: an
        // earlier one would take it from the rule it is for.
        let candidate = Candidate {
            labels: &all_labels,
            priority,
            assignee: assignee.as_ref(),
            me: &me.id,
        };
        // Pickup takes only what is unstarted.
        let unstarted = self
            .state
            .is_none_or(|state| state == IssueState::Unstarted);
        if let (Some(n), Some(state), false) = (&wanted, self.state, unstarted) {
            return Err(ProcedureError::InvalidParams(format!(
                "rule {n}: pickup only takes an unstarted issue, and `{state}` isn't unstarted"
            )));
        }
        let taken = repo.rule_for(&candidate).filter(|_| unstarted);
        match (&wanted, taken) {
            (Some(wanted), Some(first)) if &first.name != wanted => {
                return Err(ProcedureError::failed(format!(
                    "rule {} comes first and would take it from rule {wanted}: \
                     its conditions overlap",
                    first.name
                )));
            }
            (Some(wanted), None) => {
                return Err(ProcedureError::InvalidParams(format!(
                    "rule {wanted} wouldn't take it with the assignee, labels or priority \
                     given: leave them out, or the rule"
                )));
            }
            _ => {}
        }
        let filed = linear
            .file(&NewIssue {
                team,
                project: repo.project.clone(),
                title: self.title.trim().to_string(),
                description: self.description,
                state: self.state,
                labels,
                rule_labels: rule.labels,
                assignee: assignee.map(|person| person.id),
                priority,
                blocked_by: blocked_by.into_iter().map(|issue| issue.uuid).collect(),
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
            rule: taken.map(|taken| taken.name.to_string()),
            agent: taken.map(|taken| taken.rule.agent.to_string()),
        })
    }
}
