//! Linear procedures: the issues nit reads, and the documents they link
//! to, each with the key of the Linear profile it is in.

pub mod issue_get;
pub mod issue_ls;
pub mod issue_new;
pub mod issue_set;

use nit_api::linear::{BlockerInfo, DocumentInfo, IssueInfo, IssuePriority};
use nit_core::config::{Config, Priority, Project};
use nit_core::names::{IssueId, ProjectName, RepoName};

use super::ProcedureError;
use crate::linear::client::LinearError;
use crate::linear::{Document, Issue, Linear, ProfileError};

impl From<ProfileError> for ProcedureError {
    fn from(e: ProfileError) -> Self {
        ProcedureError::failed(e)
    }
}

impl From<LinearError> for ProcedureError {
    fn from(e: LinearError) -> Self {
        ProcedureError::Failed(format!("Linear: {e}"))
    }
}

/// The project a call means: the one it names, else the one project of
/// the repo it names. Refused if it names neither, or a repo with no
/// project or several, or a project and a repo that isn't its.
pub fn project_of<'a>(
    config: &'a Config,
    project: Option<&str>,
    repo: Option<&str>,
) -> Result<&'a Project, ProcedureError> {
    let repo = repo.map(RepoName::parse).transpose()?;
    let found = match (project, &repo) {
        (Some(name), _) => config.project(&ProjectName::parse(name)?),
        (None, Some(repo)) => config.project_in(repo),
        (None, None) => {
            return Err(ProcedureError::InvalidParams(
                "give `project`, or a `repo` to take it from".to_string(),
            ))
        }
    }
    .map_err(ProcedureError::failed)?;
    if let Some(repo) = repo.filter(|repo| found.repo.as_ref() != Some(repo)) {
        return Err(ProcedureError::InvalidParams(format!(
            "the project `{}` is not worked in the repo `{repo}`: give one or the other",
            found.name
        )));
    }
    Ok(found)
}

/// An issue as it was found, with the documents it links to.
pub struct Found;

impl Found {
    /// The issue `id` names in `linear`, and its documents.
    pub async fn find(
        linear: &Linear,
        id: &IssueId,
    ) -> Result<(Issue, Vec<Document>), ProcedureError> {
        let Some(issue) = linear.issue(id).await? else {
            return Err(ProcedureError::Failed(format!("no issue `{id}` in Linear")));
        };
        let documents = linear.documents(&issue.documents).await?;
        Ok((issue, documents))
    }

    /// What was found, as the wire gives it.
    pub fn info(issue: Issue, documents: Vec<Document>) -> IssueInfo {
        IssueInfo {
            identifier: issue.id.to_string(),
            title: issue.title,
            description: issue.description,
            url: issue.url,
            branch_name: issue.branch_name,
            state: issue.state,
            priority: issue.priority,
            team: issue.team.to_string(),
            project: issue.project,
            assignee: issue.assignee.map(|person| person.name),
            parent: issue.parent,
            labels: issue.labels,
            blocked_by: issue
                .blocked_by
                .into_iter()
                .map(|blocker| BlockerInfo {
                    identifier: blocker.id.to_string(),
                    done: blocker.done,
                })
                .collect(),
            documents: documents
                .into_iter()
                .map(|document| DocumentInfo {
                    title: document.title,
                    url: document.url,
                    content: document.content,
                })
                .collect(),
        }
    }
}

/// The config's word for a priority off the wire.
fn from_wire(priority: IssuePriority) -> Priority {
    match priority {
        IssuePriority::None => Priority::None,
        IssuePriority::Low => Priority::Low,
        IssuePriority::Medium => Priority::Medium,
        IssuePriority::High => Priority::High,
        IssuePriority::Urgent => Priority::Urgent,
    }
}

/// The ids `named` names, each once; one that isn't an id is refused,
/// naming it, as `field`.
fn issue_ids(field: &str, named: &[String]) -> Result<Vec<IssueId>, ProcedureError> {
    let mut ids: Vec<IssueId> = Vec::new();
    for name in named {
        let id = IssueId::parse(name.trim())
            .map_err(|e| ProcedureError::InvalidParams(format!("{field}: {e}")))?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// The issues `named` names, as Linear has them, to block `of` (an
/// issue not filed yet, if `None`): one that isn't an issue Linear has,
/// or is `of` itself, is refused, naming it, as `field`.
async fn blockers(
    field: &str,
    named: &[String],
    of: Option<&IssueId>,
    linear: &Linear,
) -> Result<Vec<Issue>, ProcedureError> {
    let ids = issue_ids(field, named)?;
    if let Some(of) = of.filter(|of| ids.contains(of)) {
        return Err(ProcedureError::InvalidParams(format!(
            "{field}: {of} can't block itself"
        )));
    }
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for id in ids {
        match linear.issue(&id).await? {
            Some(issue) => found.push(issue),
            None => missing.push(format!("`{id}`")),
        }
    }
    if !missing.is_empty() {
        return Err(ProcedureError::Failed(format!(
            "{field}: no issue {} in Linear",
            missing.join(", ")
        )));
    }
    Ok(found)
}
