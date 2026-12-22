//! [`Environment`] — what the daemon is started with, besides where its
//! files are (`nit_core::paths::AppPaths`). What the user sets is
//! `nit_core::config`.
//!
//! | Variable | Meaning | Default |
//! |---|---|---|
//! | `NIT_MUX` | The multiplexer workers' sessions go in: `rex` or `tmux` | `rex` |
//! | `NIT_MUX_SERVER` | Which of its servers: Rex's `--server`, tmux's `-L` socket | the user's own |
//! | `NIT_LINEAR_URL` | Linear's GraphQL endpoint, for a stand-in | Linear's own |
//! | `NIT_GITHUB_URL` | GitHub's API root, for a stand-in | GitHub's own |
//! | `NIT_TELEGRAM_URL` | Telegram's Bot API root, for a stand-in | Telegram's own |
//! | `GH_TOKEN`, `GITHUB_TOKEN` | The GitHub token nit calls as | `gh auth token`, at each call |
//! | `NIT_PICKUP_INTERVAL` | Seconds between looks for issues to pick up | `60` |
//!
//! The Linear key is not one of them, nor a Telegram bot's token: each
//! is a profile's, in a file the config names.

use std::env;

use crate::github::GITHUB_API_URL;
use crate::linear::client::LINEAR_API_URL;
use crate::telegram::TELEGRAM_API_URL;

/// Seconds between looks for issues to pick up, when nothing says.
const PICKUP_INTERVAL_SECS: u64 = 60;

#[derive(Debug, Clone)]
pub struct Environment {
    /// Whether it was started in the background (by a command that
    /// needed it, or `nit daemon start`), not in a terminal by `nit
    /// serve`: whether another command may restart it.
    pub detached: bool,
    /// The multiplexer workers' sessions go in, when `NIT_MUX` says:
    /// over the config's `mux`. Neither: rex.
    pub mux: Option<String>,
    /// Which of the multiplexer's servers.
    pub mux_server: Option<String>,
    /// Where Linear's API is.
    pub linear_url: String,
    /// Where GitHub's API is.
    pub github_url: String,
    /// The token GitHub is called with, when the daemon was given one;
    /// else `gh`'s, asked at each call.
    pub github_token: Option<String>,
    /// Where Telegram's Bot API is.
    pub telegram_url: String,
    /// How often pickup looks for issues.
    pub pickup_interval_secs: u64,
}

impl Environment {
    pub fn from_env() -> Self {
        let set = |name: &str| env::var(name).ok().filter(|v| !v.is_empty());
        Self {
            detached: false,
            mux: set("NIT_MUX"),
            mux_server: set("NIT_MUX_SERVER"),
            linear_url: set("NIT_LINEAR_URL").unwrap_or_else(|| LINEAR_API_URL.to_string()),
            github_url: set("NIT_GITHUB_URL").unwrap_or_else(|| GITHUB_API_URL.to_string()),
            telegram_url: set("NIT_TELEGRAM_URL").unwrap_or_else(|| TELEGRAM_API_URL.to_string()),
            github_token: set("GH_TOKEN").or_else(|| set("GITHUB_TOKEN")),
            pickup_interval_secs: set("NIT_PICKUP_INTERVAL")
                .and_then(|s| s.parse().ok())
                .unwrap_or(PICKUP_INTERVAL_SECS),
        }
    }
}
