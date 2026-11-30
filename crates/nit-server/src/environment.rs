//! [`Environment`] — what the daemon is started with, besides where its
//! files are (`nit_core::paths::AppPaths`). What the user sets is
//! `nit_core::config`.
//!
//! | Variable | Meaning | Default |
//! |---|---|---|
//! | `NIT_MUX` | The multiplexer workers' sessions go in: `rex` or `tmux` | `rex` |
//! | `NIT_MUX_SERVER` | Which of its servers: Rex's `--server`, tmux's `-L` socket | the user's own |
//! | `NIT_LINEAR_URL` | Linear's GraphQL endpoint, for a stand-in | Linear's own |
//! | `NIT_PICKUP_INTERVAL` | Seconds between looks for issues to pick up | `60` |
//! | `LINEAR_API_KEY` | The Linear API key nit reads and moves issues with | none: Linear is not read |
//! | `LINEAR_API_KEY_FILE` | A file holding it, when it is not set itself | |

use std::env;
use std::fs;

use crate::linear::client::LINEAR_API_URL;

/// Seconds between looks for issues to pick up, when nothing says.
const PICKUP_INTERVAL_SECS: u64 = 60;

#[derive(Debug, Clone)]
pub struct Environment {
    /// The multiplexer workers' sessions go in.
    pub mux: String,
    /// Which of the multiplexer's servers.
    pub mux_server: Option<String>,
    /// Where Linear's API is.
    pub linear_url: String,
    /// How often pickup looks for issues.
    pub pickup_interval_secs: u64,
    /// The Linear API key: one per nit, kept nowhere but here.
    pub linear_key: Option<String>,
}

impl Environment {
    pub fn from_env() -> Self {
        let set = |name: &str| env::var(name).ok().filter(|v| !v.is_empty());
        Self {
            mux: set("NIT_MUX").unwrap_or_else(|| "rex".to_string()),
            mux_server: set("NIT_MUX_SERVER"),
            linear_url: set("NIT_LINEAR_URL").unwrap_or_else(|| LINEAR_API_URL.to_string()),
            pickup_interval_secs: set("NIT_PICKUP_INTERVAL")
                .and_then(|s| s.parse().ok())
                .unwrap_or(PICKUP_INTERVAL_SECS),
            linear_key: set("LINEAR_API_KEY").or_else(|| {
                let file = set("LINEAR_API_KEY_FILE")?;
                fs::read_to_string(file)
                    .ok()
                    .map(|key| key.trim().to_string())
                    .filter(|key| !key.is_empty())
            }),
        }
    }
}
