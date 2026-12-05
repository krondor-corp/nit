//! `users` — a person, by email or name, whatever their case.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;
use super::super::types::NodeList;

const QUERY: &str = r#"
query FindUser($filter: UserFilter) {
  users(filter: $filter) {
    nodes { id }
  }
}
"#;

pub struct FindUser {
    pub who: String,
}

#[derive(Debug, Deserialize)]
pub struct FindUserResponse {
    pub users: NodeList<RawId>,
}

#[derive(Debug, Deserialize)]
pub struct RawId {
    pub id: String,
}

impl LinearRequest for FindUser {
    type Response = FindUserResponse;
    type Output = Option<String>;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        let is = serde_json::json!({ "eqIgnoreCase": self.who });
        serde_json::json!({ "filter": { "or": [
            { "email": is }, { "name": is }, { "displayName": is },
        ] } })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok(response.users.nodes.into_iter().next().map(|user| user.id))
    }
}
