//! `issueUpdate` — change an issue: only the fields given.

use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::super::error::Result;
use super::super::request::LinearRequest;

const QUERY: &str = r#"
mutation UpdateIssue($issueId: String!, $input: IssueUpdateInput!) {
  issueUpdate(id: $issueId, input: $input) {
    success
  }
}
"#;

/// What to change of the issue `issue_id`: what is `None` (or empty) is
/// left as it is.
#[derive(Debug, Clone, Default)]
pub struct UpdateIssue {
    pub issue_id: String,
    pub state_id: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    /// `Some(None)` assigns it to nobody.
    pub assignee_id: Option<Option<String>>,
    /// Linear's number: 0 none, 1 urgent, 4 low.
    pub priority: Option<u8>,
    pub added_label_ids: Vec<String>,
    pub removed_label_ids: Vec<String>,
}

/// What Linear answers. A failure comes back as a GraphQL error, which
/// the client has already turned into one; nothing in the answer itself
/// is read.
#[derive(Debug, Deserialize)]
pub struct UpdateIssueResponse {}

impl UpdateIssue {
    /// Whether it leaves the issue as it is.
    pub fn changes_nothing(&self) -> bool {
        self.state_id.is_none()
            && self.title.is_none()
            && self.description.is_none()
            && self.assignee_id.is_none()
            && self.priority.is_none()
            && self.added_label_ids.is_empty()
            && self.removed_label_ids.is_empty()
    }
}

impl LinearRequest for UpdateIssue {
    type Response = UpdateIssueResponse;
    type Output = ();

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> Value {
        let mut input = Map::new();
        let mut set = |field: &str, value: Value| {
            input.insert(field.to_string(), value);
        };
        if let Some(state_id) = &self.state_id {
            set("stateId", json!(state_id));
        }
        if let Some(title) = &self.title {
            set("title", json!(title));
        }
        if let Some(description) = &self.description {
            set("description", json!(description));
        }
        if let Some(assignee_id) = &self.assignee_id {
            set("assigneeId", json!(assignee_id));
        }
        if let Some(priority) = self.priority {
            set("priority", json!(priority));
        }
        if !self.added_label_ids.is_empty() {
            set("addedLabelIds", json!(self.added_label_ids));
        }
        if !self.removed_label_ids.is_empty() {
            set("removedLabelIds", json!(self.removed_label_ids));
        }
        json!({ "issueId": self.issue_id, "input": input })
    }

    fn extract(_response: Self::Response) -> Result<Self::Output> {
        Ok(())
    }
}
