//! `Reply` — a reply in a PR's review thread: the agent's answer,
//! mirrored.

use serde::Deserialize;
use serde_json::json;

use super::super::error::Result;
use super::super::request::GitHubRequest;

const QUERY: &str = r#"
mutation Reply($thread: ID!, $body: String!) {
  addPullRequestReviewThreadReply(input: {pullRequestReviewThreadId: $thread, body: $body}) {
    comment { id }
  }
}
"#;

pub struct Reply<'a> {
    /// GitHub's id for the review thread.
    pub thread: &'a str,
    pub body: &'a str,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    add_pull_request_review_thread_reply: Added,
}

#[derive(Debug, Deserialize)]
struct Added {
    comment: Comment,
}

#[derive(Debug, Deserialize)]
struct Comment {
    id: String,
}

impl GitHubRequest for Reply<'_> {
    type Response = Response;
    /// The reply's id: so it is not read back as someone else's.
    type Output = String;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        json!({ "thread": self.thread, "body": self.body })
    }

    fn extract(response: Response) -> Result<String> {
        Ok(response.add_pull_request_review_thread_reply.comment.id)
    }
}
