//! `issues`, by id, with the comments on them: where each is, what it
//! says, and what has been said on it.

use chrono::SecondsFormat;
use nit_core::names::IssueId;
use serde::Deserialize;
use serde_json::{json, Value};

use super::super::super::workspace::Asked;
use super::super::error::Result;
use super::super::request::LinearRequest;
use super::super::types::{NodeList, RawComment, RawIssueNews};

const QUERY: &str = r#"
query IssueNews($issues: IssueFilter, $first: Int, $comments: CommentFilter, $firstComments: Int) {
  issues(filter: $issues, first: $first) {
    nodes {
      identifier
      title
      description
      state { type }
    }
  }
  comments(filter: $comments, first: $firstComments) {
    nodes {
      id
      body
      quotedText
      createdAt
      user { name app }
      botActor { type }
      issue { identifier }
      documentContent { issue { identifier } }
    }
  }
}
"#;

/// The most issues Linear answers with at once.
pub const MOST: usize = 250;

/// The most comments asked for at once: the newest ones, which is how
/// Linear orders them.
const COMMENTS: usize = 100;

/// Each of `issues`, at most [`MOST`] of them, and the comments on it
/// written after the time given with it (all, if none is).
///
/// Apart from [`ListIssues`](super::list_issues::ListIssues) on purpose:
/// this is asked every minute about every issue being worked on, and
/// needs none of what makes an issue costly to read (its labels,
/// relations and documents). The comments are a list of their own, not
/// one inside each issue: Linear counts a query's cost by what it could
/// answer with, and that would be a page of them for every issue.
pub struct IssueNews<'a> {
    pub issues: &'a [Asked],
}

#[derive(Debug, Deserialize)]
pub struct IssueNewsResponse {
    issues: NodeList<RawIssueNews>,
    comments: NodeList<RawComment>,
}

impl LinearRequest for IssueNews<'_> {
    type Response = IssueNewsResponse;
    type Output = (Vec<RawIssueNews>, Vec<RawComment>);

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> Value {
        let named = |id: &IssueId| {
            json!({
                "team": { "key": { "eq": id.team().as_str() } },
                "number": { "eq": id.number() },
            })
        };
        let issues: Vec<Value> = self.issues.iter().map(|(id, _)| named(id)).collect();
        let comments: Vec<Value> = self
            .issues
            .iter()
            .map(|(id, after)| {
                // One on a part of the description is on its content, and
                // not directly on the issue.
                let mut on = json!({ "or": [
                    { "issue": named(id) },
                    { "documentContent": { "issue": named(id) } },
                ] });
                if let Some(after) = after {
                    let after = after.to_rfc3339_opts(SecondsFormat::Millis, true);
                    on["createdAt"] = json!({ "gt": after });
                }
                on
            })
            .collect();
        json!({
            "issues": { "or": issues },
            "first": self.issues.len(),
            "comments": { "or": comments },
            "firstComments": COMMENTS,
        })
    }

    fn extract(response: Self::Response) -> Result<Self::Output> {
        Ok((response.issues.nodes, response.comments.nodes))
    }
}
