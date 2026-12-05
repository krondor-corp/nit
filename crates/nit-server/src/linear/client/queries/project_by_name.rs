//! `projects` — a project, by its name.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;
use super::super::types::NodeList;

const QUERY: &str = r#"
query ProjectByName($name: String!) {
  projects(filter: { name: { eq: $name } }) {
    nodes { id }
  }
}
"#;

pub struct ProjectByName {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct ProjectByNameResponse {
    pub projects: NodeList<RawId>,
}

#[derive(Debug, Deserialize)]
pub struct RawId {
    pub id: String,
}

impl LinearRequest for ProjectByName {
    type Response = ProjectByNameResponse;
    type Output = Option<String>;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        serde_json::json!({ "name": self.name })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok(response
            .projects
            .nodes
            .into_iter()
            .next()
            .map(|project| project.id))
    }
}
