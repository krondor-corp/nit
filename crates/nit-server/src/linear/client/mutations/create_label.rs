//! `issueLabelCreate` — a team's new label.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;

const QUERY: &str = r#"
mutation CreateLabel($name: String!, $teamId: String!) {
  issueLabelCreate(input: { name: $name, teamId: $teamId }) {
    success
    issueLabel { id }
  }
}
"#;

pub struct CreateLabel {
    pub name: String,
    pub team_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLabelResponse {
    pub issue_label_create: Created,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    pub issue_label: RawId,
}

#[derive(Debug, Deserialize)]
pub struct RawId {
    pub id: String,
}

impl LinearRequest for CreateLabel {
    type Response = CreateLabelResponse;
    type Output = String;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        serde_json::json!({ "name": self.name, "teamId": self.team_id })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok(response.issue_label_create.issue_label.id)
    }
}
