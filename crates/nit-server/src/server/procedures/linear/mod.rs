//! Linear procedures: the connections nit reads Linear through, and the
//! issues and documents it reads.

pub mod connect;
pub mod connections;
pub mod disconnect;
pub mod issue_get;
pub mod issue_ls;

use nit_api::linear::{BlockerInfo, ConnectionInfo, DocumentInfo, IssueInfo};

use super::{timestamp, Ctx, ProcedureError};
use crate::linear::client::LinearError;
use crate::linear::{Connection, ConnectionError, Document, Issue};

fn connection_info(connection: &Connection, account: Option<String>) -> ConnectionInfo {
    ConnectionInfo {
        name: connection.name().to_string(),
        account,
        created_at: timestamp(connection.created_at()),
    }
}

fn issue_info(issue: Issue, documents: Vec<Document>) -> IssueInfo {
    IssueInfo {
        identifier: issue.identifier,
        title: issue.title,
        description: issue.description,
        url: issue.url,
        branch_name: issue.branch_name,
        state: issue.state,
        state_type: issue.state_type,
        priority: issue.priority,
        team: issue.team,
        project: issue.project,
        parent: issue.parent,
        labels: issue.labels,
        blocked_by: issue
            .blocked_by
            .into_iter()
            .map(|blocker| BlockerInfo {
                identifier: blocker.identifier,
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

/// The issue `identifier` names, with the documents it links to, from
/// the connection named or, with none named, the first that has it.
pub async fn find_issue(
    ctx: &Ctx<'_>,
    identifier: &str,
    connection: Option<&str>,
) -> Result<(Issue, Vec<Document>), ProcedureError> {
    let db = &ctx.state.db;
    let endpoint = &ctx.state.place.linear_url;
    let candidates = match connection {
        Some(name) => vec![Connection::pick(db, Some(name)).await?],
        None => Connection::list(db).await?,
    };
    if candidates.is_empty() {
        return Err(ConnectionError::None.into());
    }
    for candidate in &candidates {
        let linear = candidate.client(endpoint);
        if let Some(issue) = linear.issue(identifier).await? {
            let documents = linear.documents(&issue.document_slugs).await?;
            return Ok((issue, documents));
        }
    }
    Err(ProcedureError::Failed(format!(
        "no issue `{identifier}` in Linear, as far as nit's connections can see"
    )))
}

impl From<ConnectionError> for ProcedureError {
    fn from(e: ConnectionError) -> Self {
        match e {
            ConnectionError::Database(e) => ProcedureError::Internal(e.to_string()),
            ConnectionError::InvalidName(_) => ProcedureError::InvalidParams(e.to_string()),
            other => ProcedureError::Failed(other.to_string()),
        }
    }
}

impl From<LinearError> for ProcedureError {
    fn from(e: LinearError) -> Self {
        ProcedureError::Failed(format!("Linear: {e}"))
    }
}
