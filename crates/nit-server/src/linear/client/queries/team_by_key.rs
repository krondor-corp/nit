//! `teams` — a team, by its key.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;
use super::super::types::NodeList;

const QUERY: &str = r#"
query TeamByKey($key: String!) {
  teams(filter: { key: { eq: $key } }) {
    nodes { id }
  }
}
"#;

pub struct TeamByKey {
    pub key: String,
}

#[derive(Debug, Deserialize)]
pub struct TeamByKeyResponse {
    pub teams: NodeList<RawId>,
}

#[derive(Debug, Deserialize)]
pub struct RawId {
    pub id: String,
}

impl LinearRequest for TeamByKey {
    type Response = TeamByKeyResponse;
    type Output = Option<String>;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        serde_json::json!({ "key": self.key })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok(response.teams.nodes.into_iter().next().map(|team| team.id))
    }
}
