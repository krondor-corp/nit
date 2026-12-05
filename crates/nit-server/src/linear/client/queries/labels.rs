//! `issueLabels` — labels by name, whatever their case: the
//! workspace's and every team's.

use serde::Deserialize;

use super::super::error::Result;
use super::super::request::LinearRequest;
use super::super::types::NodeList;

const QUERY: &str = r#"
query ListLabels($filter: IssueLabelFilter) {
  issueLabels(filter: $filter, first: 250) {
    nodes { id name team { id } }
  }
}
"#;

pub struct ListLabels {
    pub names: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListLabelsResponse {
    pub issue_labels: NodeList<RawLabel>,
}

#[derive(Debug, Deserialize)]
pub struct RawLabel {
    pub id: String,
    pub name: String,
    /// None for a workspace label, any team's.
    pub team: Option<RawId>,
}

#[derive(Debug, Deserialize)]
pub struct RawId {
    pub id: String,
}

impl LinearRequest for ListLabels {
    type Response = ListLabelsResponse;
    type Output = Vec<RawLabel>;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        let each: Vec<serde_json::Value> = self
            .names
            .iter()
            .map(|name| serde_json::json!({ "name": { "eqIgnoreCase": name } }))
            .collect();
        serde_json::json!({ "filter": { "or": each } })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok(response.issue_labels.nodes)
    }
}
