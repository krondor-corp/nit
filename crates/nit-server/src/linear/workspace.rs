//! [`Linear`] — Linear as one connection sees it: what nit asks of it.

use std::io;
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use nit_api::linear::StateKind;
use nit_core::config::ConfigError;
use nit_core::names::IssueId;

use super::client::mutations::update_issue_status::UpdateIssueStatus;
use super::client::queries::documents::Documents;
use super::client::queries::list_issues::ListIssues;
use super::client::queries::viewer::Viewer;
use super::client::queries::workflow_states::ListWorkflowStates;
use super::client::{Client, LinearError};
use super::document::{Document, DocumentSlug};
use super::issue::{Issue, IssueFilter};

/// How many issues one listing asks Linear for.
const PAGE: i32 = 100;

/// Why nit has no Linear key to use.
#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error(
        "nit has no Linear key: set `linear_key_file` in the config (`nit config edit`), or \
         start its daemon with LINEAR_API_KEY set"
    )]
    None,
    #[error("the Linear key file {path}: {error}")]
    Unreadable { path: PathBuf, error: io::Error },
    #[error("the Linear key file {0} is empty")]
    Empty(PathBuf),
    #[error(transparent)]
    Config(#[from] ConfigError),
}

/// Who a key is, as Linear says.
#[derive(Debug, Clone)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
}

pub struct Linear(Client);

impl Linear {
    /// Linear's API at `endpoint`, called with `api_key`.
    pub fn new(endpoint: &str, api_key: &str) -> Self {
        Self(Client::new(endpoint, api_key))
    }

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
        filter.insert(
            "team".into(),
            json!({ "key": { "eq": wanted.team.as_str() } }),
        );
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
        let listed = ListIssues {
            filter: Value::Object(filter),
            first: PAGE,
        };
        self.0
            .execute(listed)
            .await?
            .into_iter()
            .map(Issue::try_from)
            .collect()
    }

    /// The issue `id` names; `None` when this connection has no such
    /// issue.
    pub async fn issue(&self, id: &IssueId) -> Result<Option<Issue>, LinearError> {
        let filter = json!({
            "team": { "key": { "eq": id.team().as_str() } },
            "number": { "eq": id.number() },
        });
        let found = self.0.execute(ListIssues { filter, first: 1 }).await?;
        found.into_iter().next().map(Issue::try_from).transpose()
    }

    /// Move `issue` to its team's first state of the `started` kind (In
    /// Progress, usually). What that state is called.
    pub async fn start(&self, issue: &Issue) -> Result<String, LinearError> {
        let filter = json!({
            "team": { "key": { "eq": issue.team.as_str() } },
            "type": { "eq": StateKind::Started },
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
                issue_id: issue.uuid.clone(),
                state_id: state.id,
            })
            .await?;
        Ok(state.name)
    }

    /// These documents, with their text. Ones the key can't read are
    /// simply not there.
    pub async fn documents(&self, slugs: &[DocumentSlug]) -> Result<Vec<Document>, LinearError> {
        if slugs.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = slugs.iter().map(DocumentSlug::to_string).collect();
        let raw = self.0.execute(Documents::by_slug_ids(&ids)).await?;
        Ok(raw.into_iter().map(Document::from).collect())
    }
}
