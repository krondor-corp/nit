//! Linear procedures: the connections nit reads Linear through, and the
//! issues and documents it reads.

pub mod connect;
pub mod connections;
pub mod disconnect;
pub mod issue_get;
pub mod issue_ls;

use nit_api::linear::{BlockerInfo, ConnectionInfo, DocumentInfo, IssueInfo};
use nit_core::names::{ConnectionName, IssueId};

use super::{timestamp, Ctx, ProcedureError};
use crate::linear::client::LinearError;
use crate::linear::{Connection, ConnectionError, Document, Issue};

impl From<&Connection> for ConnectionInfo {
    fn from(connection: &Connection) -> Self {
        ConnectionInfo {
            name: connection.name().to_string(),
            account: None,
            created_at: timestamp(connection.created_at()),
        }
    }
}

impl From<ConnectionError> for ProcedureError {
    fn from(e: ConnectionError) -> Self {
        match e {
            ConnectionError::Database(e) => ProcedureError::internal(e),
            other => ProcedureError::failed(other),
        }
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
    /// The issue `id` names and its documents, from the connection
    /// named or, with none named, the first that has it.
    pub async fn find(
        ctx: &Ctx<'_>,
        id: &IssueId,
        connection: Option<&ConnectionName>,
    ) -> Result<(Issue, Vec<Document>), ProcedureError> {
        let db = &ctx.state.db;
        let candidates = match connection {
            Some(name) => vec![Connection::pick(Some(name), db).await?],
            None => Connection::ls(db).await?,
        };
        if candidates.is_empty() {
            return Err(ConnectionError::None.into());
        }
        for candidate in &candidates {
            let linear = candidate.open(&ctx.state.environment.linear_url);
            if let Some(issue) = linear.issue(id).await? {
                let documents = linear.documents(&issue.documents).await?;
                return Ok((issue, documents));
            }
        }
        Err(ProcedureError::Failed(format!(
            "no issue `{id}` in Linear, as far as nit's connections can see"
        )))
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
