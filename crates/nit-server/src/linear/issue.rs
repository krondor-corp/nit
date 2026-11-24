//! [`Issue`] — a Linear issue, as nit uses it.

use nit_core::names::{IssueId, TeamKey};
use nit_core::pickup::Person;

use super::client::types::RawIssue;
use super::client::LinearError;
use super::document::DocumentSlug;

/// The kinds of state that mean an issue is finished.
const DONE: [&str; 2] = ["completed", "canceled"];

/// An issue that blocks another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocker {
    pub id: IssueId,
    /// Whether it is finished: completed or canceled.
    pub done: bool,
}

#[derive(Debug, Clone)]
pub struct Issue {
    /// Linear's own id for it, which changing it takes.
    pub uuid: String,
    pub id: IssueId,
    pub title: String,
    /// Markdown.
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
    pub team: TeamKey,
    pub project: Option<String>,
    /// Its parent issue, as `KRO-3 Title`.
    pub parent: Option<String>,
    pub labels: Vec<String>,
    pub blocked_by: Vec<Blocker>,
    /// The documents attached to it, and the ones its description links
    /// to.
    pub documents: Vec<DocumentSlug>,
}

impl Issue {
    /// Whether an issue that blocks this one is still open.
    pub fn is_blocked(&self) -> bool {
        self.blocked_by.iter().any(|blocker| !blocker.done)
    }

    /// The open issues blocking this one.
    pub fn open_blockers(&self) -> impl Iterator<Item = &IssueId> {
        self.blocked_by.iter().filter(|b| !b.done).map(|b| &b.id)
    }
}

impl TryFrom<RawIssue> for Issue {
    type Error = LinearError;

    fn try_from(raw: RawIssue) -> Result<Self, LinearError> {
        let unreadable = |what: &str, said: &str| {
            LinearError::Other(format!("Linear gave {what} nit can't read: `{said}`"))
        };
        let id = IssueId::parse(&raw.identifier)
            .map_err(|_| unreadable("an issue id", &raw.identifier))?;
        let team =
            TeamKey::parse(&raw.team.key).map_err(|_| unreadable("a team key", &raw.team.key))?;
        let mut blocked_by = Vec::new();
        for relation in raw.inverse_relations.nodes {
            if relation.relation_type != "blocks" {
                continue;
            }
            let blocker = &relation.issue;
            blocked_by.push(Blocker {
                id: IssueId::parse(&blocker.identifier)
                    .map_err(|_| unreadable("an issue id", &blocker.identifier))?,
                done: blocker
                    .state
                    .as_ref()
                    .is_some_and(|state| DONE.contains(&state.state_type.as_str())),
            });
        }
        let mut documents: Vec<DocumentSlug> = raw
            .documents
            .nodes
            .into_iter()
            .map(|document| DocumentSlug::from_linear(document.slug_id))
            .collect();
        for slug in DocumentSlug::linked_in(raw.description.as_deref().unwrap_or_default()) {
            if !documents.contains(&slug) {
                documents.push(slug);
            }
        }
        Ok(Self {
            uuid: raw.id,
            id,
            title: raw.title,
            description: raw.description.filter(|d| !d.trim().is_empty()),
            url: raw.url,
            branch_name: raw.branch_name,
            state: raw.state.name,
            state_type: raw.state.state_type,
            priority: raw.priority,
            sort_order: raw.sort_order,
            assignee: raw.assignee.map(|user| Person {
                id: user.id,
                name: user.name,
                email: user.email,
            }),
            team,
            project: raw.project.map(|p| p.name),
            parent: raw.parent.map(|p| format!("{} {}", p.identifier, p.title)),
            labels: raw.labels.nodes.into_iter().map(|l| l.name).collect(),
            blocked_by,
            documents,
        })
    }
}

/// Which of a team's issues a listing wants.
#[derive(Debug, Clone)]
pub struct IssueFilter {
    pub team: TeamKey,
    pub projects: Vec<String>,
    /// Every one of these labels.
    pub labels: Vec<String>,
    /// Linear's kinds of state: `unstarted`, `started`, …. Empty is all.
    pub state_types: Vec<String>,
    /// Only those assigned to the key's own user.
    pub mine: bool,
}

impl IssueFilter {
    /// Every issue of `team`.
    pub fn team(team: TeamKey) -> Self {
        Self {
            team,
            projects: Vec::new(),
            labels: Vec::new(),
            state_types: Vec::new(),
            mine: false,
        }
    }
}
