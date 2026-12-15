//! `issue_set` — change a Linear issue after it is filed.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::IssueInfo;
use nit_core::names::{IssueId, ProfileName};

use super::{blockers, from_wire, issue_ids, linear_for, Found};
use crate::linear::IssueChange;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::linear::IssueSet;

/// The names in `labels`, trimmed; a blank one is refused, as `field`.
fn named(field: &str, labels: &[String]) -> Result<Vec<String>, ProcedureError> {
    labels
        .iter()
        .map(|label| match label.trim() {
            "" => Err(ProcedureError::InvalidParams(format!(
                "{field}: one is blank"
            ))),
            label => Ok(label.to_string()),
        })
        .collect()
}

#[async_trait]
impl Procedure for IssueSet {
    fn description() -> &'static str {
        "Changes a Linear issue: only what is named changes, all in one go. `state` is backlog, \
         unstarted, started, completed or canceled: it moves to its team's first state of that \
         type. `assignee` is `me` (whoever the key of the issue's Linear profile is), `none`, or one user's \
         email or name, bot users included. `add_labels` and `remove_labels` must each be a \
         label Linear has; the issue's other labels stay. `priority` is none, low, medium, \
         high or urgent. `blocked_by` adds issues that block it (`KRO-12`), each one Linear \
         has and not this one; `unblocked_by` takes off ones that do; what else blocks it \
         stays. A wrong one is refused, naming it, and the issue is left as it was. \
         A worker changes only the issues of its own Linear profile. Returns the issue as it \
         now stands."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<IssueInfo, ProcedureError> {
        // A branch name is taken for the id it carries.
        let id = IssueId::in_branch(&self.issue)
            .ok_or(())
            .or_else(|()| IssueId::parse(&self.issue))?;
        let profile = self
            .profile
            .as_deref()
            .map(ProfileName::parse)
            .transpose()?;
        if self.is_empty() {
            return Err(ProcedureError::InvalidParams(
                "it names nothing to change".to_string(),
            ));
        }
        let title = match self.title.as_deref().map(str::trim) {
            Some("") => {
                return Err(ProcedureError::InvalidParams(
                    "title: it is blank".to_string(),
                ))
            }
            title => title.map(str::to_string),
        };
        let add_labels = named("add_labels", &self.add_labels)?;
        let remove_labels = named("remove_labels", &self.remove_labels)?;
        if let Some(both) = add_labels
            .iter()
            .find(|name| remove_labels.iter().any(|r| r.eq_ignore_ascii_case(name)))
        {
            return Err(ProcedureError::InvalidParams(format!(
                "`{both}` is both added and removed"
            )));
        }
        let unblocked_by = issue_ids("unblocked_by", &self.unblocked_by)?;
        let linear = linear_for(ctx, id.team(), profile.as_ref(), None).await?;
        let Some(issue) = linear.issue(&id).await? else {
            return Err(ProcedureError::Failed(format!("no issue `{id}` in Linear")));
        };
        let blocked_by = blockers("blocked_by", &self.blocked_by, Some(&id), &linear).await?;
        if let Some(both) = blocked_by
            .iter()
            .find(|blocker| unblocked_by.contains(&blocker.id))
        {
            return Err(ProcedureError::InvalidParams(format!(
                "{} is both added and taken off as a blocker",
                both.id
            )));
        }
        let mut unblocked = Vec::new();
        for gone in &unblocked_by {
            let Some(blocker) = issue.blocked_by.iter().find(|b| b.id == *gone) else {
                return Err(ProcedureError::InvalidParams(format!(
                    "unblocked_by: {gone} doesn't block {id}"
                )));
            };
            unblocked.push(blocker.relation.clone());
        }
        // One that blocks it already is left as it is.
        let blocked_by = blocked_by
            .into_iter()
            .filter(|blocker| !issue.blocked_by.iter().any(|b| b.id == blocker.id))
            .map(|blocker| blocker.uuid)
            .collect();
        let assignee = match self.assignee.as_deref().map(str::trim) {
            None => None,
            Some("") => {
                return Err(ProcedureError::InvalidParams(
                    "assignee: it is blank".to_string(),
                ))
            }
            Some("none") => Some(None),
            Some("me") => Some(Some(linear.viewer().await?.id)),
            Some(who) => Some(Some(linear.user(who).await?.id)),
        };
        let change = IssueChange {
            state: self.state,
            title,
            description: self.description,
            assignee,
            priority: self.priority.map(from_wire),
            add_labels,
            remove_labels,
            blocked_by,
            unblocked,
        };
        linear.change(&issue, &change).await?;
        let (issue, documents) = Found::find(&linear, &id).await?;
        Ok(Found::info(issue, documents))
    }
}
