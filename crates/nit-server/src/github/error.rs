//! What a call to GitHub can fail with.

#[derive(Debug, thiserror::Error)]
pub enum GitHubError {
    #[error(
        "nit has no GitHub login to use: run `gh auth login`, or start its daemon with \
         GH_TOKEN set ({0})"
    )]
    NoToken(String),
    #[error("HTTP request failed: {0}")]
    Http(String),
    #[error("HTTP {status}: {body}")]
    Status { status: u16, body: String },
    #[error("failed to parse response: {msg} — body: {body}")]
    Parse { msg: String, body: String },
    #[error("GraphQL error: {0}")]
    GraphQL(String),
    #[error("no data in response")]
    NoData,
    #[error("`origin` is not a GitHub repository: {0}")]
    NotGitHub(String),
}

pub type Result<T> = std::result::Result<T, GitHubError>;
