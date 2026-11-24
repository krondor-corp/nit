//! `issueUpdate` — move an issue to a state. Ported from jig.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;

const QUERY: &str = r#"
mutation UpdateIssueStatus($issueId: String!, $stateId: String!) {
  issueUpdate(id: $issueId, input: { stateId: $stateId }) {
    success
    issue {
      identifier
      state { type }
    }
  }
}
"#;

pub struct UpdateIssueStatus {
    pub issue_id: String,
    pub state_id: String,
}

/// What Linear answers. A failure comes back as a GraphQL error, which
/// the client has already turned into one; nothing in the answer itself
/// is read.
#[derive(Debug, Deserialize)]
pub struct UpdateIssueStatusResponse {}

impl LinearRequest for UpdateIssueStatus {
    type Response = UpdateIssueStatusResponse;
    type Output = ();

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        serde_json::json!({
            "issueId": self.issue_id,
            "stateId": self.state_id,
        })
    }

    fn extract(_response: Self::Response) -> Result<Self::Output> {
        Ok(())
    }
}
