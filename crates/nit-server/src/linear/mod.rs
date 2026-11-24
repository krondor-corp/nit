//! Linear: where issues live. nit reads them, and the documents they
//! link to, through connections the account has given it.
//!
//! Linear specifically: there is no provider layer between nit and its
//! API. The client is jig's, ported ([`client`]).

pub mod client;
pub mod identifier;

use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};

use nit_core::pickup::Person;

use crate::db::Database;
use client::mutations::update_issue_status::UpdateIssueStatus;
use client::queries::documents::Documents;
use client::queries::list_issues::ListIssues;
use client::queries::viewer::Viewer;
use client::queries::workflow_states::ListWorkflowStates;
use client::types::{RawDocument, RawIssue};
use client::{Client, LinearError};
use identifier::parse_identifier;

/// How many issues one listing asks Linear for.
const PAGE: i32 = 100;
/// What marks a link to a Linear document in an issue's text.
const DOCUMENT_PATH: &str = "/document/";

#[derive(Debug, thiserror::Error)]
pub enum ConnectionError {
    #[error("`{0}` is not a connection name: use lowercase letters, digits and single dashes")]
    InvalidName(String),
    #[error("there is no Linear connection `{0}`: see `nit config linear ls`")]
    NotFound(String),
    #[error("there is no Linear connection: add one with `nit config linear connect <name>`")]
    None,
    #[error("there is more than one Linear connection ({0}): say which")]
    Ambiguous(String),
    #[error(transparent)]
    Linear(#[from] LinearError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A Linear API key the account gave nit, by name.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Connection {
    name: String,
    api_key: String,
    created_at: DateTime<Utc>,
}

impl Connection {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    /// A client that calls Linear with this connection's key.
    pub fn client(&self, endpoint: &str) -> Linear {
        Linear(Client::new(endpoint, &self.api_key))
    }

    /// Keep `api_key` as the connection `name`, replacing one of that
    /// name. The caller has already seen Linear accept the key.
    pub async fn save(db: &Database, name: &str, api_key: &str) -> Result<Self, ConnectionError> {
        let well_formed = !name.is_empty()
            && name.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            });
        if !well_formed {
            return Err(ConnectionError::InvalidName(name.to_string()));
        }
        Ok(sqlx::query_as(
            "INSERT INTO linear_connections (name, api_key, created_at) VALUES (?, ?, ?) \
             ON CONFLICT (name) DO UPDATE SET api_key = excluded.api_key \
             RETURNING name, api_key, created_at",
        )
        .bind(name)
        .bind(api_key)
        .bind(Utc::now())
        .fetch_one(&**db)
        .await?)
    }

    /// Every connection, by name.
    pub async fn list(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as("SELECT name, api_key, created_at FROM linear_connections ORDER BY name")
            .fetch_all(&**db)
            .await
    }

    /// The connection `name`; with no name, the only one there is.
    pub async fn pick(db: &Database, name: Option<&str>) -> Result<Self, ConnectionError> {
        let mut all = Self::list(db).await?;
        match name {
            Some(name) => all
                .into_iter()
                .find(|c| c.name == name)
                .ok_or_else(|| ConnectionError::NotFound(name.to_string())),
            None => match all.len() {
                0 => Err(ConnectionError::None),
                1 => Ok(all.remove(0)),
                _ => {
                    let names: Vec<_> = all.iter().map(|c| c.name.as_str()).collect();
                    Err(ConnectionError::Ambiguous(names.join(", ")))
                }
            },
        }
    }

    /// Forget the connection. Whether there was one.
    pub async fn remove(db: &Database, name: &str) -> Result<bool, sqlx::Error> {
        let done = sqlx::query("DELETE FROM linear_connections WHERE name = ?")
            .bind(name)
            .execute(&**db)
            .await?;
        Ok(done.rows_affected() > 0)
    }
}

/// Who a key is, as Linear says.
#[derive(Debug, Clone)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
}

/// An issue that blocks another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocker {
    pub identifier: String,
    /// Whether it is finished: completed or canceled.
    pub done: bool,
}

/// A Linear document, with its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub title: String,
    pub url: String,
    /// Markdown.
    pub content: String,
}

/// An issue, as nit uses it.
#[derive(Debug, Clone)]
pub struct Issue {
    /// Linear's own id for it, which changing it takes.
    pub id: String,
    /// `KRO-12`.
    pub identifier: String,
    pub title: String,
    pub description: Option<String>,
    pub url: String,
    /// The branch name Linear suggests for it.
    pub branch_name: Option<String>,
    /// What the team calls the state: `In Progress`.
    pub state: String,
    /// Linear's own kind for the state, which is what rules go by:
    /// `triage`, `backlog`, `unstarted`, `started`, `completed`,
    /// `canceled`.
    pub state_type: String,
    /// 0 is none; 1 is urgent, 4 is low.
    pub priority: u8,
    /// Where it sits on the team's board: lower is higher up.
    pub sort_order: f64,
    pub assignee: Option<Person>,
    pub team: String,
    pub project: Option<String>,
    pub parent: Option<String>,
    pub labels: Vec<String>,
    pub blocked_by: Vec<Blocker>,
    /// The slug ids of the documents attached to it, and of the ones its
    /// description links to.
    pub document_slugs: Vec<String>,
}

impl Issue {
    /// Whether an issue that blocks this one is still open.
    pub fn is_blocked(&self) -> bool {
        self.blocked_by.iter().any(|blocker| !blocker.done)
    }
}

impl From<RawIssue> for Issue {
    fn from(raw: RawIssue) -> Self {
        let blocked_by = raw
            .inverse_relations
            .nodes
            .into_iter()
            .filter(|relation| relation.relation_type == "blocks")
            .map(|relation| Blocker {
                done: relation
                    .issue
                    .state
                    .is_some_and(|s| matches!(s.state_type.as_str(), "completed" | "canceled")),
                identifier: relation.issue.identifier,
            })
            .collect();
        let mut document_slugs: Vec<String> =
            raw.documents.nodes.into_iter().map(|d| d.slug_id).collect();
        for slug in linked_documents(raw.description.as_deref().unwrap_or_default()) {
            if !document_slugs.contains(&slug) {
                document_slugs.push(slug);
            }
        }
        Self {
            id: raw.id,
            sort_order: raw.sort_order,
            assignee: raw.assignee.map(|user| Person {
                id: user.id,
                name: user.name,
                email: user.email,
            }),
            identifier: raw.identifier,
            title: raw.title,
            description: raw.description.filter(|d| !d.trim().is_empty()),
            url: raw.url,
            branch_name: raw.branch_name,
            state: raw.state.name,
            state_type: raw.state.state_type,
            priority: raw.priority,
            team: raw.team.key,
            project: raw.project.map(|p| p.name),
            parent: raw.parent.map(|p| format!("{} {}", p.identifier, p.title)),
            labels: raw.labels.nodes.into_iter().map(|l| l.name).collect(),
            blocked_by,
            document_slugs,
        }
    }
}

impl From<RawDocument> for Document {
    fn from(raw: RawDocument) -> Self {
        Self {
            title: raw.title,
            url: raw.url,
            content: raw.content.unwrap_or_default(),
        }
    }
}

/// The slug ids of the Linear documents `text` links to. A document's
/// link ends `/document/<title-in-words>-<slug id>`.
pub fn linked_documents(text: &str) -> Vec<String> {
    let mut slugs = Vec::new();
    for (at, _) in text.match_indices(DOCUMENT_PATH) {
        let rest = &text[at + DOCUMENT_PATH.len()..];
        let last = rest
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .next()
            .unwrap_or_default();
        let slug = last.rsplit('-').next().unwrap_or_default();
        if !slug.is_empty() && !slugs.iter().any(|known| known == slug) {
            slugs.push(slug.to_string());
        }
    }
    slugs
}

/// Which issues a listing wants.
#[derive(Debug, Clone, Default)]
pub struct IssueFilter {
    /// The team's key: `KRO`.
    pub team: String,
    pub projects: Vec<String>,
    /// Every one of these labels.
    pub labels: Vec<String>,
    /// Linear's state kinds: `unstarted`, `started`, ….
    pub state_types: Vec<String>,
    /// Only those assigned to the key's own user.
    pub mine: bool,
}

/// Linear, as one connection sees it.
pub struct Linear(Client);

impl From<Client> for Linear {
    fn from(client: Client) -> Self {
        Self(client)
    }
}

impl Linear {
    /// Who the key is. Also how a key is checked.
    pub async fn viewer(&self) -> Result<Account, LinearError> {
        let viewer = self.0.execute(Viewer).await?;
        Ok(Account {
            id: viewer.id,
            name: viewer.name,
            email: viewer.email,
        })
    }

    pub async fn issues(&self, wanted: &IssueFilter) -> Result<Vec<Issue>, LinearError> {
        let mut filter = Map::new();
        filter.insert("team".into(), json!({ "key": { "eq": wanted.team } }));
        if !wanted.projects.is_empty() {
            filter.insert(
                "project".into(),
                json!({ "name": { "in": wanted.projects } }),
            );
        }
        if !wanted.state_types.is_empty() {
            filter.insert(
                "state".into(),
                json!({ "type": { "in": wanted.state_types } }),
            );
        }
        if !wanted.labels.is_empty() {
            let each: Vec<Value> = wanted
                .labels
                .iter()
                .map(|label| json!({ "labels": { "name": { "eqIgnoreCase": label } } }))
                .collect();
            filter.insert("and".into(), Value::Array(each));
        }
        if wanted.mine {
            let me = self.viewer().await?;
            filter.insert("assignee".into(), json!({ "id": { "eq": me.id } }));
        }
        let raw = self
            .0
            .execute(ListIssues {
                filter: Value::Object(filter),
                first: PAGE,
            })
            .await?;
        Ok(raw.into_iter().map(Issue::from).collect())
    }

    /// The issue `identifier` names (`KRO-12`, or a branch name with one
    /// in it); `None` when this connection has no such issue.
    pub async fn issue(&self, identifier: &str) -> Result<Option<Issue>, LinearError> {
        let (team, number) = parse_identifier(identifier)
            .ok_or_else(|| LinearError::Other(format!("`{identifier}` is not an issue id")))?;
        let filter = json!({ "team": { "key": { "eq": team } }, "number": { "eq": number } });
        let raw = self.0.execute(ListIssues { filter, first: 1 }).await?;
        Ok(raw.into_iter().next().map(Issue::from))
    }

    /// Move `issue` to its team's first state of the `started` kind (In
    /// Progress, usually). What that state is called.
    pub async fn start(&self, issue: &Issue) -> Result<String, LinearError> {
        let filter = json!({
            "team": { "key": { "eq": issue.team } },
            "type": { "eq": "started" },
        });
        let mut states = self.0.execute(ListWorkflowStates { filter }).await?;
        states.sort_by(|a, b| a.position.total_cmp(&b.position));
        let Some(state) = states.into_iter().next() else {
            return Err(LinearError::Other(format!(
                "the team {} has no state of the `started` kind",
                issue.team
            )));
        };
        self.0
            .execute(UpdateIssueStatus {
                issue_id: issue.id.clone(),
                state_id: state.id,
            })
            .await?;
        Ok(state.name)
    }

    /// The documents with these slug ids, with their text. Ones the key
    /// can't read are simply not there.
    pub async fn documents(&self, slug_ids: &[String]) -> Result<Vec<Document>, LinearError> {
        if slug_ids.is_empty() {
            return Ok(Vec::new());
        }
        let raw = self.0.execute(Documents::by_slug_ids(slug_ids)).await?;
        Ok(raw.into_iter().map(Document::from).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_links_in_an_issue_s_text_are_found_by_their_slug() {
        let text = "See [the plan](https://linear.app/krondor/document/sync-plan-v2-1a2b3c4d5e6f) \
                    and https://linear.app/krondor/document/notes-0f9e8d7c6b5a.\n\
                    Not one: https://linear.app/krondor/issue/KRO-1/document-the-api";
        assert_eq!(linked_documents(text), ["1a2b3c4d5e6f", "0f9e8d7c6b5a"]);
        assert!(linked_documents("nothing here").is_empty());
    }
}
