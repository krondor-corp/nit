//! The GitHub client: GraphQL for PRs, their threads and checks, and
//! the REST call for a failed job's log.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;

use super::error::{GitHubError, Result};
use super::remote::Remote;
use super::request::GitHubRequest;

pub const GITHUB_API_URL: &str = "https://api.github.com";

/// Bounds on a whole request and on connecting: a poll that hangs must
/// fail, not stop the next.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    /// The API's root: `https://api.github.com`, or a stand-in's.
    base: String,
    token: String,
}

#[derive(Serialize)]
struct GqlBody {
    query: &'static str,
    variables: Value,
}

#[derive(Debug, Deserialize)]
struct GqlResponse<T> {
    data: Option<T>,
    errors: Option<Vec<GqlError>>,
}

#[derive(Debug, Deserialize)]
struct GqlError {
    message: String,
}

impl Client {
    /// A client for the API at `base`, as the person: `token` (the
    /// daemon's `GH_TOKEN` or `GITHUB_TOKEN`), else what `gh auth token`
    /// prints now.
    pub async fn new(base: &str, token: Option<&str>) -> Result<Self> {
        let token = match token {
            Some(token) => token.to_string(),
            None => {
                let out = Command::new("gh")
                    .args(["auth", "token"])
                    .output()
                    .await
                    .map_err(|e| GitHubError::NoToken(e.to_string()))?;
                let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !out.status.success() || token.is_empty() {
                    let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    return Err(GitHubError::NoToken(said));
                }
                token
            }
        };
        Ok(Self::with_token(base, &token))
    }

    pub fn with_token(base: &str, token: &str) -> Self {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .user_agent("nit")
            .build()
            .expect("http client builds");
        Self {
            http,
            base: base.trim_end_matches('/').to_string(),
            token: token.to_string(),
        }
    }

    pub async fn execute<R: GitHubRequest>(&self, request: R) -> Result<R::Output> {
        let response: R::Response = self.graphql(R::QUERY, request.variables()).await?;
        R::extract(response)
    }

    async fn graphql<T: DeserializeOwned>(
        &self,
        query: &'static str,
        variables: Value,
    ) -> Result<T> {
        let response = self
            .http
            .post(format!("{}/graphql", self.base))
            .bearer_auth(&self.token)
            .json(&GqlBody { query, variables })
            .send()
            .await
            .map_err(|e| GitHubError::Http(e.to_string()))?;
        let status = response.status().as_u16();
        let text = response
            .text()
            .await
            .map_err(|e| GitHubError::Http(e.to_string()))?;
        if status >= 400 {
            return Err(GitHubError::Status { status, body: text });
        }
        let gql: GqlResponse<T> = serde_json::from_str(&text).map_err(|e| GitHubError::Parse {
            msg: e.to_string(),
            body: text.clone(),
        })?;
        if let Some(errors) = gql.errors {
            let messages: Vec<String> = errors.into_iter().map(|e| e.message).collect();
            return Err(GitHubError::GraphQL(messages.join("; ")));
        }
        gql.data.ok_or(GitHubError::NoData)
    }

    /// The last `lines` lines of an Actions job's log: what a failing
    /// check is said with.
    pub async fn job_log_tail(&self, remote: &Remote, job: u64, lines: usize) -> Result<String> {
        let url = format!(
            "{}/repos/{}/{}/actions/jobs/{job}/logs",
            self.base, remote.owner, remote.name
        );
        let response = self
            .http
            .get(url)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| GitHubError::Http(e.to_string()))?;
        let status = response.status().as_u16();
        let text = response
            .text()
            .await
            .map_err(|e| GitHubError::Http(e.to_string()))?;
        if status >= 400 {
            return Err(GitHubError::Status { status, body: text });
        }
        let all: Vec<&str> = text.lines().collect();
        Ok(all[all.len().saturating_sub(lines)..].join("\n"))
    }
}
