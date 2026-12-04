//! `Resolve` — a PR's review thread resolved: the agent's resolving it,
//! mirrored.

use serde::Deserialize;
use serde_json::json;

use super::super::error::Result;
use super::super::request::GitHubRequest;

const QUERY: &str = r#"
mutation Resolve($thread: ID!) {
  resolveReviewThread(input: {threadId: $thread}) { thread { id } }
}
"#;

pub struct Resolve<'a> {
    /// GitHub's id for the review thread.
    pub thread: &'a str,
}

#[derive(Debug, Deserialize)]
pub struct Response {}

impl GitHubRequest for Resolve<'_> {
    type Response = Response;
    type Output = ();

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        json!({ "thread": self.thread })
    }

    fn extract(_: Response) -> Result<()> {
        Ok(())
    }
}
