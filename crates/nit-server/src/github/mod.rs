//! GitHub: finding a worker's PR, reading what it should hear about
//! (review threads, checks, conflicts), and mirroring its answers back.
//!
//! nit holds no token. Each call borrows the person's: `GH_TOKEN` or
//! `GITHUB_TOKEN` when set, else what `gh auth token` prints, so `gh
//! auth login` is the whole of the setup. Calls go to GitHub's API over
//! HTTP, like Linear's ([`crate::linear`]), at `NIT_GITHUB_URL` (a
//! stand-in, in tests).
//!
//! - [`client`]: the HTTP client, and one file per operation under
//!   [`queries`] and [`mutations`], each a [`GitHubRequest`].
//! - [`remote`]: which repository on GitHub a checkout's `origin` is.

pub mod client;
pub mod error;
pub mod mutations;
pub mod queries;
pub mod remote;
pub mod request;

pub use client::{Client, GITHUB_API_URL};

/// What every post nit makes for an agent ends with, after who it is
/// ([`signed`]): so nit never reads its own posts back as someone's
/// comment.
pub const MARKER: &str = "via [nit](https://nit.krondor.org)";

/// `body`, signed by who wrote it (`opus in Claude Code`): it goes up
/// under the person's login, so a reviewer can tell it from them, and
/// find what nit is.
pub fn signed(body: &str, who: &str) -> String {
    format!("{body}\n\n— *{who}, {MARKER}*")
}
pub use error::GitHubError;
pub use remote::Remote;
pub use request::GitHubRequest;
