//! `issueRelationDelete` — take a relation between two issues off.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;

const QUERY: &str = r#"
mutation DeleteRelation($id: String!) {
  issueRelationDelete(id: $id) {
    success
  }
}
"#;

/// The relation `id` names, by Linear's own id for it.
pub struct DeleteRelation {
    pub id: String,
}

/// What Linear answers. A failure comes back as a GraphQL error; nothing
/// in the answer itself is read.
#[derive(Debug, Deserialize)]
pub struct DeleteRelationResponse {}

impl LinearRequest for DeleteRelation {
    type Response = DeleteRelationResponse;
    type Output = ();

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        serde_json::json!({ "id": self.id })
    }

    fn extract(_response: Self::Response) -> Result<Self::Output> {
        Ok(())
    }
}
