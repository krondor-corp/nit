//! [`Linear`] — Linear as one connection sees it: what nit asks of it.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};

use nit_api::linear::IssueState;
use nit_core::config::{ConfigError, Priority};
use nit_core::names::{IssueId, TeamKey};

use super::client::mutations::create_issue::CreateIssue;
use super::client::mutations::create_label::CreateLabel;
use super::client::mutations::create_relation::CreateRelation;
use super::client::mutations::delete_relation::DeleteRelation;
use super::client::mutations::update_issue::UpdateIssue;
use super::client::queries::documents::Documents;
use super::client::queries::find_user::FindUser;
use super::client::queries::issue_news::{IssueNews, MOST};
use super::client::queries::labels::{ListLabels, RawLabel};
use super::client::queries::list_issues::ListIssues;
use super::client::queries::project_by_name::ProjectByName;
use super::client::queries::team_by_key::TeamByKey;
use super::client::queries::viewer::Viewer;
use super::client::queries::workflow_states::ListWorkflowStates;
use super::client::{Client, LinearError};
use super::comment::Comment;
use super::document::{Document, DocumentSlug};
use super::issue::{Issue, IssueFilter};

/// How many issues one listing asks Linear for.
const PAGE: i32 = 100;

/// Why nit has no Linear key to use: none, or not one it can tell is
/// the right one.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error(
        "nit has no Linear profile: add one to the config (`nit config edit`), \
         [profiles.<name>] with the `key_file` that holds its Linear key"
    )]
    None,
    #[error("more than one Linear profile has a team {team} ({profiles}): name the profile")]
    Ambiguous { team: TeamKey, profiles: String },
    #[error("no Linear profile has a team {team} (there is {profiles})")]
    NoTeam { team: TeamKey, profiles: String },
    #[error("Linear, asking which profile has a team {team}: {error}")]
    Asking { team: TeamKey, error: LinearError },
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
    /// Its state; unstarted if none.
    pub state: Option<IssueState>,
    /// By name, whatever their case: Linear must have each, or nothing
    /// is filed.
    pub labels: Vec<String>,
    /// A pickup rule's labels, by name: found whatever their case, or
    /// made in the team.
    pub rule_labels: Vec<String>,
    /// Linear's id for who it is assigned to: see [`Linear::user`].
    pub assignee: Option<String>,
    pub priority: Priority,
    /// Linear's own ids for the issues that block it.
    pub blocked_by: Vec<String>,
}

/// What to change of an issue: what is `None` (or empty) stays as it
/// is.
#[derive(Debug, Clone, Default)]
pub struct IssueChange {
    /// It moves to the team's first state of this type.
    pub state: Option<IssueState>,
    pub title: Option<String>,
    pub description: Option<String>,
    /// Linear's id for who it is assigned to (see [`Linear::user`]);
    /// `Some(None)` is nobody.
    pub assignee: Option<Option<String>>,
    pub priority: Option<Priority>,
    /// Labels to add and to take off, by name, whatever their case:
    /// Linear must have each, or nothing changes.
    pub add_labels: Vec<String>,
    pub remove_labels: Vec<String>,
    /// Linear's own ids for issues that are to block it.
    pub blocked_by: Vec<String>,
    /// Linear's own ids for the relations to take off: see
    /// [`Blocker::relation`](super::issue::Blocker::relation).
    pub unblocked: Vec<String>,
}

/// An issue filed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filed {
    pub identifier: String,
    pub url: String,
}

/// An issue asked after, and when the newest comment on it that is known
/// of was written: only those since are wanted, or all if none is.
pub type Asked = (IssueId, Option<DateTime<Utc>>);

/// An issue as the watch finds it: see [`Linear::news_of`].
#[derive(Debug, Clone)]
pub struct News {
    pub state: IssueState,
    pub title: String,
    /// Markdown.
    pub description: Option<String>,
    pub comments: Vec<Comment>,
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
        if !wanted.states.is_empty() {
            filter.insert("state".into(), json!({ "type": { "in": wanted.states } }));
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

    /// Whether the key's workspace has a team of key `team`.
    pub async fn has_team(&self, team: &TeamKey) -> Result<bool, LinearError> {
        let found = self
            .0
            .execute(TeamByKey {
                key: team.to_string(),
            })
            .await?;
        Ok(found.is_some())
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

    /// Each of the issues `asked` as it is now, with the comments on it
    /// written after the time given with it (all, if none is), oldest
    /// first: in one query. One this connection has no such issue as is
    /// not in the answer.
    pub async fn news_of(&self, asked: &[Asked]) -> Result<HashMap<IssueId, News>, LinearError> {
        let parse = |said: &str| {
            IssueId::parse(said).map_err(|_| {
                LinearError::Other(format!("Linear gave an issue id nit can't read: `{said}`"))
            })
        };
        let mut news = HashMap::new();
        for asked in asked.chunks(MOST) {
            let (issues, comments) = self.0.execute(IssueNews { issues: asked }).await?;
            for issue in issues {
                let found = News {
                    state: issue.state.r#type,
                    title: issue.title,
                    description: issue.description.filter(|d| !d.trim().is_empty()),
                    comments: Vec::new(),
                };
                news.insert(parse(&issue.identifier)?, found);
            }
            for raw in comments {
                let on = raw.on().map(parse).transpose()?;
                if let Some(issue) = on.and_then(|id| news.get_mut(&id)) {
                    issue.comments.push(Comment::from(raw));
                }
            }
        }
        for issue in news.values_mut() {
            issue.comments.sort_by_key(|comment| comment.at);
        }
        Ok(news)
    }

    /// Everything said on the issue `id`, oldest first.
    pub async fn comments_on(&self, id: &IssueId) -> Result<Vec<Comment>, LinearError> {
        let mut news = self.news_of(&[(id.clone(), None)]).await?;
        Ok(news
            .remove(id)
            .map(|issue| issue.comments)
            .unwrap_or_default())
    }

    /// Move `issue` to started: its team's first state of that type (In
    /// Progress, usually).
    pub async fn start(&self, issue: &Issue) -> Result<(), LinearError> {
        let state_id = self.state_id(&issue.team, IssueState::Started).await?;
        self.0
            .execute(UpdateIssue {
                issue_id: issue.uuid.clone(),
                state_id: Some(state_id),
                ..UpdateIssue::default()
            })
            .await?;
        Ok(())
    }

    /// The open states `team` has a state of, in order: what an issue
    /// can be filed in.
    pub async fn states(&self, team: &TeamKey) -> Result<Vec<IssueState>, LinearError> {
        let filter = json!({
            "team": { "key": { "eq": team.as_str() } },
            "type": { "in": IssueState::OPEN },
        });
        let found = self.0.execute(ListWorkflowStates { filter }).await?;
        Ok(IssueState::OPEN
            .into_iter()
            .filter(|state| found.iter().any(|raw| raw.r#type == *state))
            .collect())
    }

    /// Linear's id for `state` in `team`: the first of the team's own
    /// states of that type, where it sits on the board.
    async fn state_id(&self, team: &TeamKey, state: IssueState) -> Result<String, LinearError> {
        let filter = json!({
            "team": { "key": { "eq": team.as_str() } },
            "type": { "eq": state },
        });
        let mut found = self.0.execute(ListWorkflowStates { filter }).await?;
        found.sort_by(|a, b| a.position.total_cmp(&b.position));
        found.into_iter().next().map(|raw| raw.id).ok_or_else(|| {
            LinearError::Other(format!(
                "the team {team} has no state of the `{state}` type"
            ))
        })
    }

    /// The one user `who` is: their email, name or display name,
    /// whatever its case, bot users included. Nobody, or more than one,
    /// fails it, naming `who`.
    pub async fn user(&self, who: &str) -> Result<Account, LinearError> {
        let mut found = self
            .0
            .execute(FindUser {
                who: who.to_string(),
            })
            .await?;
        match found.len() {
            0 => Err(LinearError::Other(format!(
                "Linear has no one called `{who}`"
            ))),
            1 => {
                let user = found.remove(0);
                Ok(Account {
                    id: user.id,
                    name: user.name,
                    email: user.email,
                })
            }
            _ => {
                let each: Vec<String> = found
                    .iter()
                    .map(|user| match &user.email {
                        Some(email) => format!("{} <{email}>", user.name),
                        None => user.name.clone(),
                    })
                    .collect();
                Err(LinearError::Other(format!(
                    "`{who}` is more than one in Linear ({}): name one by email",
                    each.join(", ")
                )))
            }
        }
    }

    /// File `new` in its team (and project), in its state: unstarted
    /// (Todo, usually) unless it says, which is what pickup looks at.
    /// A label it names that Linear hasn't got fails it, before anything
    /// is made; a rule's label is made in the team, and one that can't
    /// be fails it, saying so. What blocks it is said once it is filed.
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
        let state = new.state.unwrap_or(IssueState::Unstarted);
        let state_id = Some(self.state_id(&new.team, state).await?);
        let mut names: Vec<&String> = Vec::new();
        for name in new.rule_labels.iter().chain(&new.labels) {
            if !names.iter().any(|had| had.eq_ignore_ascii_case(name)) {
                names.push(name);
            }
        }
        let found = self
            .usable_labels(&team, names.iter().map(|name| name.as_str()))
            .await?;
        let usable = |name: &str| find_label(&found, name);
        let unknown: Vec<String> = new
            .labels
            .iter()
            .filter(|name| usable(name).is_none())
            .filter(|name| !new.rule_labels.iter().any(|r| r.eq_ignore_ascii_case(name)))
            .map(|name| format!("`{name}`"))
            .collect();
        if !unknown.is_empty() {
            return Err(missing(format!(
                "Linear has no label {} in the team {}",
                unknown.join(", "),
                new.team
            )));
        }
        let mut label_ids = Vec::new();
        for name in names {
            let id = match usable(name) {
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
        let made = self
            .0
            .execute(CreateIssue {
                team_id: team,
                project_id: project,
                state_id,
                title: new.title.clone(),
                description: new.description.clone(),
                label_ids,
                assignee_id: new.assignee.clone(),
                priority: new.priority.to_linear(),
            })
            .await?;
        for blocker in &new.blocked_by {
            self.block(blocker, &made.id).await.map_err(|e| {
                LinearError::Other(format!(
                    "{} was filed, but what blocks it couldn't be said: {e}",
                    made.identifier
                ))
            })?;
        }
        Ok(Filed {
            identifier: made.identifier,
            url: made.url,
        })
    }

    /// Change `issue` as `change` says, in one call, then what blocks
    /// it: a state its team hasn't got, or a label Linear hasn't, fails
    /// it before anything changes.
    pub async fn change(&self, issue: &Issue, change: &IssueChange) -> Result<(), LinearError> {
        let state_id = match change.state {
            Some(state) => Some(self.state_id(&issue.team, state).await?),
            None => None,
        };
        let mut added_label_ids = Vec::new();
        let mut removed_label_ids = Vec::new();
        if !change.add_labels.is_empty() || !change.remove_labels.is_empty() {
            let team = self
                .0
                .execute(TeamByKey {
                    key: issue.team.to_string(),
                })
                .await?
                .ok_or_else(|| LinearError::Other(format!("Linear has no team {}", issue.team)))?;
            let named = change.add_labels.iter().chain(&change.remove_labels);
            let found = self
                .usable_labels(&team, named.clone().map(String::as_str))
                .await?;
            let unknown: Vec<String> = named
                .filter(|name| find_label(&found, name).is_none())
                .map(|name| format!("`{name}`"))
                .collect();
            if !unknown.is_empty() {
                return Err(LinearError::Other(format!(
                    "Linear has no label {} in the team {}",
                    unknown.join(", "),
                    issue.team
                )));
            }
            let ids = |names: &[String]| -> Vec<String> {
                names
                    .iter()
                    .filter_map(|name| find_label(&found, name))
                    .map(|label| label.id.clone())
                    .collect()
            };
            added_label_ids = ids(&change.add_labels);
            removed_label_ids = ids(&change.remove_labels);
        }
        let update = UpdateIssue {
            issue_id: issue.uuid.clone(),
            state_id,
            title: change.title.clone(),
            description: change.description.clone(),
            assignee_id: change.assignee.clone(),
            priority: change.priority.map(Priority::to_linear),
            added_label_ids,
            removed_label_ids,
        };
        if !update.changes_nothing() {
            self.0.execute(update).await?;
        }
        for blocker in &change.blocked_by {
            self.block(blocker, &issue.uuid).await?;
        }
        for relation in &change.unblocked {
            self.0
                .execute(DeleteRelation {
                    id: relation.clone(),
                })
                .await?;
        }
        Ok(())
    }

    /// `blocker` blocks `blocked`, both by Linear's own ids.
    async fn block(&self, blocker: &str, blocked: &str) -> Result<(), LinearError> {
        self.0
            .execute(CreateRelation {
                blocker: blocker.to_string(),
                blocked: blocked.to_string(),
            })
            .await
    }

    /// Of the labels `names` names, whatever their case, those the team
    /// `team_id`'s issues can have: its own and the workspace's.
    async fn usable_labels<'a>(
        &self,
        team_id: &str,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<Vec<RawLabel>, LinearError> {
        let names: Vec<String> = names.into_iter().map(str::to_string).collect();
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let found = self.0.execute(ListLabels { names }).await?;
        Ok(found
            .into_iter()
            .filter(|label| label.team.as_ref().is_none_or(|t| t.id == team_id))
            .collect())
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

/// The label of `labels` called `name`, whatever its case.
fn find_label<'a>(labels: &'a [RawLabel], name: &str) -> Option<&'a RawLabel> {
    labels
        .iter()
        .find(|label| label.name.eq_ignore_ascii_case(name))
}
