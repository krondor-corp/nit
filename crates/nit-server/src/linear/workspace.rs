//! [`Linear`] — Linear as one connection sees it: what nit asks of it.

use std::io;
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use nit_api::linear::{StateType, WorkflowState};
use nit_core::config::{Assign, ConfigError, Priority};
use nit_core::names::{IssueId, TeamKey};

use super::client::mutations::create_issue::CreateIssue;
use super::client::mutations::create_label::CreateLabel;
use super::client::mutations::update_issue_status::UpdateIssueStatus;
use super::client::queries::documents::Documents;
use super::client::queries::find_user::FindUser;
use super::client::queries::labels::ListLabels;
use super::client::queries::list_issues::ListIssues;
use super::client::queries::project_by_name::ProjectByName;
use super::client::queries::team_by_key::TeamByKey;
use super::client::queries::viewer::Viewer;
use super::client::queries::workflow_states::{ListWorkflowStates, RawWorkflowState};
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

/// An issue to file.
#[derive(Debug, Clone)]
pub struct NewIssue {
    pub team: TeamKey,
    /// Its project, by name.
    pub project: Option<String>,
    pub title: String,
    pub description: String,
    /// Its state, by name; the team's first unstarted one if none.
    pub state: Option<String>,
    /// By name: found whatever their case, or made in the team.
    pub labels: Vec<String>,
    pub assignee: Assign,
    pub priority: Priority,
}

/// An issue filed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filed {
    pub identifier: String,
    pub url: String,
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

    /// Move `issue` to its team's first state of the `started` type (In
    /// Progress, usually). What that state is called.
    pub async fn start(&self, issue: &Issue) -> Result<String, LinearError> {
        let filter = json!({
            "team": { "key": { "eq": issue.team.as_str() } },
            "type": { "eq": StateType::Started },
        });
        let mut states = self.0.execute(ListWorkflowStates { filter }).await?;
        states.sort_by(|a, b| a.position.total_cmp(&b.position));
        let Some(state) = states.into_iter().next() else {
            return Err(LinearError::Other(format!(
                "the team {} has no state of the `started` type",
                issue.team
            )));
        };
        self.0
            .execute(UpdateIssueStatus {
                issue_id: issue.uuid.clone(),
                state_id: state.state.id,
            })
            .await?;
        Ok(state.state.name)
    }

    /// `team`'s open states (triage to started), in board order: by type,
    /// then where each sits among its type.
    pub async fn states(&self, team: &TeamKey) -> Result<Vec<WorkflowState>, LinearError> {
        let filter = json!({
            "team": { "key": { "eq": team.as_str() } },
            "type": { "in": StateType::OPEN },
        });
        let mut states = self.0.execute(ListWorkflowStates { filter }).await?;
        let rank =
            |of: &RawWorkflowState| StateType::OPEN.iter().position(|t| *t == of.state.r#type);
        states.sort_by(|a, b| {
            rank(a)
                .cmp(&rank(b))
                .then(a.position.total_cmp(&b.position))
        });
        Ok(states.into_iter().map(|raw| raw.state).collect())
    }

    /// File `new` in its team (and project), in the team's first state
    /// of the `unstarted` type (Todo, usually): what pickup looks at.
    /// A label Linear hasn't got is made in the team; one that can't be
    /// fails it, saying so.
    pub async fn file(&self, new: &NewIssue) -> Result<Filed, LinearError> {
        let missing = |what: String| LinearError::Other(what);
        let team = self
            .0
            .execute(TeamByKey {
                key: new.team.to_string(),
            })
            .await?
            .ok_or_else(|| missing(format!("Linear has no team {}", new.team)))?;
        let project = match &new.project {
            Some(name) => Some(
                self.0
                    .execute(ProjectByName { name: name.clone() })
                    .await?
                    .ok_or_else(|| missing(format!("Linear has no project `{name}`")))?,
            ),
            None => None,
        };
        let mut label_ids = Vec::new();
        if !new.labels.is_empty() {
            let found = self
                .0
                .execute(ListLabels {
                    names: new.labels.clone(),
                })
                .await?;
            for name in &new.labels {
                // The team's own, else the workspace's.
                let usable = found.iter().find(|label| {
                    label.name.eq_ignore_ascii_case(name)
                        && label.team.as_ref().is_none_or(|t| t.id == team)
                });
                let id = match usable {
                    Some(label) => label.id.clone(),
                    None => self
                        .0
                        .execute(CreateLabel {
                            name: name.clone(),
                            team_id: team.clone(),
                        })
                        .await
                        .map_err(|e| {
                            missing(format!(
                                "the label `{name}` isn't in Linear, and it couldn't be made: {e}"
                            ))
                        })?,
                };
                label_ids.push(id);
            }
        }
        let assignee_id = match &new.assignee {
            Assign::Nobody => None,
            Assign::Me => Some(self.viewer().await?.id),
            Assign::Person(who) => Some(
                self.0
                    .execute(FindUser { who: who.clone() })
                    .await?
                    .ok_or_else(|| missing(format!("Linear has no one called `{who}`")))?,
            ),
        };
        let states = self.states(&new.team).await?;
        let state_id = match &new.state {
            Some(name) => Some(
                states
                    .iter()
                    .find(|state| state.name.eq_ignore_ascii_case(name))
                    .ok_or_else(|| missing(format!("the team {} has no state `{name}`", new.team)))?
                    .id
                    .clone(),
            ),
            None => states
                .iter()
                .find(|state| state.r#type == StateType::Unstarted)
                .map(|state| state.id.clone()),
        };
        let made = self
            .0
            .execute(CreateIssue {
                team_id: team,
                project_id: project,
                state_id,
                title: new.title.clone(),
                description: new.description.clone(),
                label_ids,
                assignee_id,
                priority: new.priority.to_linear(),
            })
            .await?;
        Ok(Filed {
            identifier: made.identifier,
            url: made.url,
        })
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
