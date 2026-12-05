//! Linear procedures: the issues nit reads, and the documents they link
//! to, with the daemon's key (`LINEAR_API_KEY`).

pub mod issue_get;
pub mod issue_ls;
pub mod issue_new;

use nit_api::linear::{BlockerInfo, DocumentInfo, IssueInfo};
use nit_core::names::IssueId;

use super::{Ctx, ProcedureError};
use crate::linear::client::LinearError;
use crate::linear::{Document, Issue, KeyError};

impl From<KeyError> for ProcedureError {
    fn from(e: KeyError) -> Self {
        ProcedureError::failed(e)
    }
}

impl From<LinearError> for ProcedureError {
    fn from(e: LinearError) -> Self {
        ProcedureError::Failed(format!("Linear: {e}"))
    }
}

/// An issue as it was found, with the documents it links to.
pub struct Found;

impl Found {
    /// The issue `id` names, and its documents.
    pub async fn find(
        ctx: &Ctx<'_>,
        id: &IssueId,
    ) -> Result<(Issue, Vec<Document>), ProcedureError> {
        let linear = ctx.state.linear().await?;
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
            state_type: issue.state_type,
            priority: issue.priority,
            team: issue.team.to_string(),
            project: issue.project,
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
