//! `PrForBranch` — the newest PR whose head is a branch, if there is one.

use serde::Deserialize;
use serde_json::json;

use super::super::error::Result;
use super::super::request::GitHubRequest;
use super::pr_status::PrState;

const QUERY: &str = r#"
query PrForBranch($owner: String!, $name: String!, $branch: String!) {
  repository(owner: $owner, name: $name) {
    pullRequests(headRefName: $branch, first: 1, orderBy: {field: CREATED_AT, direction: DESC}) {
      nodes { number url isDraft state }
    }
  }
}
"#;

pub struct PrForBranch<'a> {
    pub owner: &'a str,
    pub name: &'a str,
    pub branch: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundPr {
    pub number: u64,
    pub url: String,
    pub is_draft: bool,
    pub state: PrState,
}

#[derive(Debug, Deserialize)]
pub struct Response {
    repository: Repository,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_requests: Nodes<FoundPr>,
}

#[derive(Debug, Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

impl GitHubRequest for PrForBranch<'_> {
    type Response = Response;
    type Output = Option<FoundPr>;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        json!({ "owner": self.owner, "name": self.name, "branch": self.branch })
    }

    fn extract(response: Response) -> Result<Option<FoundPr>> {
        Ok(response.repository.pull_requests.nodes.into_iter().next())
    }
}
