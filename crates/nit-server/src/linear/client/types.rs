//! The shapes Linear answers in. Ported from jig, with documents added.

use chrono::{DateTime, Utc};
use nit_api::linear::IssueState;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct NodeList<T> {
    pub nodes: Vec<T>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawIssue {
    pub id: String,
    pub identifier: String,
    pub title: String,
    pub description: Option<String>,
    pub url: String,
    pub priority: u8,
    /// Where the issue sits on the team's board: lower is higher up.
    #[serde(default)]
    pub sort_order: f64,
    pub branch_name: Option<String>,
    pub state: RawState,
    pub project: Option<RawProject>,
    pub team: RawTeam,
    #[serde(default)]
    pub assignee: Option<RawUser>,
    pub parent: Option<RawParentRef>,
    pub labels: NodeList<RawLabel>,
    pub inverse_relations: NodeList<RawRelation>,
    pub documents: NodeList<RawDocumentRef>,
}

#[derive(Debug, Deserialize)]
pub struct RawParentRef {
    pub identifier: String,
    pub title: String,
}

/// An issue's state: nit reads only its type.
#[derive(Debug, Deserialize)]
pub struct RawState {
    pub r#type: IssueState,
}

#[derive(Debug, Deserialize)]
pub struct RawProject {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct RawTeam {
    pub key: String,
}

#[derive(Debug, Deserialize)]
pub struct RawUser {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawLabel {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct RawIssueRef {
    pub identifier: String,
    pub state: Option<RawState>,
}

/// An issue as the watch reads it.
#[derive(Debug, Deserialize)]
pub struct RawIssueNews {
    pub identifier: String,
    pub title: String,
    pub description: Option<String>,
    pub state: RawState,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawComment {
    pub id: String,
    /// Markdown.
    pub body: String,
    /// What it is on, if it is on a part of the description.
    pub quoted_text: Option<String>,
    pub created_at: DateTime<Utc>,
    /// The Linear user who wrote it: none, for an integration's.
    pub user: Option<RawCommenter>,
    /// The bot it is credited to, if it is a bot's.
    pub bot_actor: Option<RawBot>,
    /// The issue, unless it is on a part of the description, which is
    /// where the issue is then.
    pub issue: Option<RawCommented>,
    pub document_content: Option<RawContent>,
}

impl RawComment {
    /// The issue it is on, by its id.
    pub fn on(&self) -> Option<&str> {
        let content = self.document_content.as_ref();
        let issue = self.issue.as_ref();
        issue
            .or_else(|| content.and_then(|content| content.issue.as_ref()))
            .map(|issue| issue.identifier.as_str())
    }
}

#[derive(Debug, Deserialize)]
pub struct RawCommenter {
    pub name: String,
    /// Whether it is an installed app, not a person.
    pub app: bool,
}

#[derive(Debug, Deserialize)]
pub struct RawBot {}

#[derive(Debug, Deserialize)]
pub struct RawCommented {
    pub identifier: String,
}

#[derive(Debug, Deserialize)]
pub struct RawContent {
    pub issue: Option<RawCommented>,
}

/// A relation, seen from the issue it points at: `issue` blocks (or
/// relates to) the one that was asked for.
#[derive(Debug, Deserialize)]
pub struct RawRelation {
    /// Linear's id for the relation, which taking it off takes.
    pub id: String,
    #[serde(rename = "type")]
    pub relation_type: String,
    pub issue: RawIssueRef,
}

/// A document, without its text.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawDocumentRef {
    pub slug_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawDocument {
    pub title: String,
    pub slug_id: String,
    pub url: String,
    /// Markdown.
    pub content: Option<String>,
}
