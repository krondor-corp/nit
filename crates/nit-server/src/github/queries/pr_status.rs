//! `PrStatus` — a PR as a worker hears about it: draft or ready, open or
//! not, whether it conflicts with its base, its head's checks, and its
//! review threads with their comments.

use serde::Deserialize;
use serde_json::json;

use super::super::error::Result;
use super::super::request::GitHubRequest;

const QUERY: &str = r#"
query PrStatus($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      number url isDraft state mergeable headRefOid
      commits(last: 1) { nodes { commit { statusCheckRollup { contexts(first: 100) { nodes {
        __typename
        ... on CheckRun { name conclusion detailsUrl databaseId }
        ... on StatusContext { context state targetUrl }
      } } } } } }
      reviewThreads(first: 100) { nodes {
        id isResolved isOutdated path line startLine
        comments(first: 100) { nodes { id body createdAt author { login } } }
      } }
    }
  }
}
"#;

pub struct PrStatus<'a> {
    pub owner: &'a str,
    pub name: &'a str,
    pub number: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PrState {
    Open,
    Merged,
    Closed,
}

impl PrState {
    pub const fn as_str(self) -> &'static str {
        match self {
            PrState::Open => "open",
            PrState::Merged => "merged",
            PrState::Closed => "closed",
        }
    }
}

/// A PR, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pr {
    pub number: u64,
    pub url: String,
    pub is_draft: bool,
    pub state: PrState,
    /// It can't merge into its base as it is.
    pub conflicts: bool,
    /// Its head commit: what its checks are of.
    pub head: String,
    pub checks: Vec<Check>,
    pub threads: Vec<ReviewThread>,
}

/// A check on the PR's head, or a commit status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub failed: bool,
    /// The Actions job it is, whose log can be read.
    pub job: Option<u64>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewThread {
    /// GitHub's id for it: what a reply and resolving it name.
    pub id: String,
    pub resolved: bool,
    /// What it was on has changed since.
    pub outdated: bool,
    pub path: Option<String>,
    /// The last line it is on, in the PR's head; none when it is on the
    /// file, or what it was on is gone.
    pub line: Option<u32>,
    /// The first, when it is on more than one.
    pub start_line: Option<u32>,
    pub comments: Vec<ReviewComment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewComment {
    pub id: String,
    /// Who wrote it: a GitHub login.
    pub author: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct Response {
    repository: Repository,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_request: RawPr,
}

#[derive(Debug, Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPr {
    number: u64,
    url: String,
    is_draft: bool,
    state: PrState,
    mergeable: String,
    head_ref_oid: String,
    commits: Nodes<RawCommitNode>,
    review_threads: Nodes<RawThread>,
}

#[derive(Debug, Deserialize)]
struct RawCommitNode {
    commit: RawCommit,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCommit {
    status_check_rollup: Option<RawRollup>,
}

#[derive(Debug, Deserialize)]
struct RawRollup {
    contexts: Nodes<RawContext>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "__typename")]
enum RawContext {
    #[serde(rename_all = "camelCase")]
    CheckRun {
        name: String,
        conclusion: Option<String>,
        details_url: Option<String>,
        database_id: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    StatusContext {
        context: String,
        state: String,
        target_url: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawThread {
    id: String,
    is_resolved: bool,
    is_outdated: bool,
    path: Option<String>,
    line: Option<u32>,
    start_line: Option<u32>,
    comments: Nodes<RawComment>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawComment {
    id: String,
    body: String,
    created_at: String,
    author: Option<RawAuthor>,
}

#[derive(Debug, Deserialize)]
struct RawAuthor {
    login: String,
}

impl From<RawContext> for Check {
    fn from(raw: RawContext) -> Self {
        match raw {
            RawContext::CheckRun {
                name,
                conclusion,
                details_url,
                database_id,
            } => {
                let failed = matches!(
                    conclusion.as_deref(),
                    Some(
                        "FAILURE"
                            | "TIMED_OUT"
                            | "CANCELLED"
                            | "ACTION_REQUIRED"
                            | "STARTUP_FAILURE"
                    )
                );
                // Only an Actions job has a log to read.
                let actions = details_url
                    .as_deref()
                    .is_some_and(|u| u.contains("/actions/"));
                Check {
                    name,
                    failed,
                    job: database_id.filter(|_| actions),
                    url: details_url,
                }
            }
            RawContext::StatusContext {
                context,
                state,
                target_url,
            } => Check {
                name: context,
                failed: matches!(state.as_str(), "FAILURE" | "ERROR"),
                job: None,
                url: target_url,
            },
        }
    }
}

impl GitHubRequest for PrStatus<'_> {
    type Response = Response;
    type Output = Pr;

    const QUERY: &'static str = QUERY;

    fn variables(&self) -> serde_json::Value {
        json!({ "owner": self.owner, "name": self.name, "number": self.number })
    }

    fn extract(response: Response) -> Result<Pr> {
        let raw = response.repository.pull_request;
        let checks = raw
            .commits
            .nodes
            .into_iter()
            .next()
            .and_then(|node| node.commit.status_check_rollup)
            .map(|rollup| rollup.contexts.nodes.into_iter().map(Check::from).collect())
            .unwrap_or_default();
        let threads = raw
            .review_threads
            .nodes
            .into_iter()
            .map(|thread| ReviewThread {
                id: thread.id,
                resolved: thread.is_resolved,
                outdated: thread.is_outdated,
                path: thread.path,
                line: thread.line,
                start_line: thread.start_line,
                comments: thread
                    .comments
                    .nodes
                    .into_iter()
                    .map(|comment| ReviewComment {
                        id: comment.id,
                        author: comment
                            .author
                            .map_or_else(|| "ghost".to_string(), |a| a.login),
                        body: comment.body,
                        created_at: comment.created_at,
                    })
                    .collect(),
            })
            .collect();
        Ok(Pr {
            number: raw.number,
            url: raw.url,
            is_draft: raw.is_draft,
            state: raw.state,
            conflicts: raw.mergeable == "CONFLICTING",
            head: raw.head_ref_oid,
            checks,
            threads,
        })
    }
}
