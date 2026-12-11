//! `issueRelationCreate` — one issue blocks another.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;

const QUERY: &str = r#"
mutation CreateRelation($issueId: String!, $relatedIssueId: String!) {
  issueRelationCreate(input: { issueId: $issueId, relatedIssueId: $relatedIssueId, type: blocks }) {
    success
  }
}
"#;

/// `blocker` blocks `blocked`: both are Linear's own ids for them.
pub struct CreateRelation {
    pub blocker: String,
    pub blocked: String,
}

/// What Linear answers. A failure comes back as a GraphQL error; nothing
/// in the answer itself is read.
#[derive(Debug, Deserialize)]
pub struct CreateRelationResponse {}

impl LinearRequest for CreateRelation {
    type Response = CreateRelationResponse;
    type Output = ();

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        serde_json::json!({ "issueId": self.blocker, "relatedIssueId": self.blocked })
    }

    fn extract(_response: Self::Response) -> Result<Self::Output> {
        Ok(())
    }
}
