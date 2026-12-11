//! `users` — everyone whose email, name or display name this is,
//! whatever its case: people and bot users both.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;
use super::super::types::NodeList;

const QUERY: &str = r#"
query FindUser($filter: UserFilter) {
  users(filter: $filter) {
    nodes { id name email }
  }
}
"#;

pub struct FindUser {
    pub who: String,
}

#[derive(Debug, Deserialize)]
pub struct FindUserResponse {
    pub users: NodeList<RawUser>,
}

#[derive(Debug, Deserialize)]
pub struct RawUser {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
}

impl LinearRequest for FindUser {
    type Response = FindUserResponse;
    type Output = Vec<RawUser>;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        let is = serde_json::json!({ "eqIgnoreCase": self.who });
        serde_json::json!({ "filter": { "or": [
            { "email": is }, { "name": is }, { "displayName": is },
        ] } })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok(response.users.nodes)
    }
}
