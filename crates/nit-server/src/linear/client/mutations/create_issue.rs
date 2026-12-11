//! `issueCreate` — a new issue.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;

const QUERY: &str = r#"
mutation CreateIssue($input: IssueCreateInput!) {
  issueCreate(input: $input) {
    success
    issue { id identifier url }
  }
}
"#;

pub struct CreateIssue {
    pub team_id: String,
    pub project_id: Option<String>,
    pub state_id: Option<String>,
    pub title: String,
    pub description: String,
    pub label_ids: Vec<String>,
    pub assignee_id: Option<String>,
    /// Linear's number: 0 none, 1 urgent, 4 low.
    pub priority: u8,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateIssueResponse {
    pub issue_create: Created,
}

#[derive(Debug, Deserialize)]
pub struct Created {
    pub issue: RawIssue,
}

#[derive(Debug, Deserialize)]
pub struct RawIssue {
    /// Linear's own id for it.
    pub id: String,
    pub identifier: String,
    pub url: String,
}

impl LinearRequest for CreateIssue {
    type Response = CreateIssueResponse;
    type Output = RawIssue;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        serde_json::json!({ "input": {
            "teamId": self.team_id,
            "projectId": self.project_id,
            "stateId": self.state_id,
            "title": self.title,
            "description": self.description,
            "labelIds": self.label_ids,
            "assigneeId": self.assignee_id,
            "priority": self.priority,
        } })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok(response.issue_create.issue)
    }
}
