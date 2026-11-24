//! [`Environment`] — what the daemon is started with, from its
//! environment. What the account sets is `nit_core::config`.
//!
//! | Variable | Meaning | Default |
//! |---|---|---|
//! | `NIT_DATA_DIR` | Where the database, the log and workers' files live | see `nit_core::paths` |
//! | `NIT_SOCKET` | The unix socket commands call | `nit.sock` in the data directory |
//! | `NIT_MUX` | The multiplexer workers' sessions go in: `rex` or `tmux` | `rex` |
//! | `NIT_MUX_SERVER` | Which of its servers: Rex's `--server`, tmux's `-L` socket | the account's own |
//! | `NIT_LINEAR_URL` | Linear's GraphQL endpoint, for a stand-in | Linear's own |
//! | `NIT_PICKUP_INTERVAL` | Seconds between looks for issues to pick up | `60` |
//! | `LOG_LEVEL` | `trace` … `error` | `info` |
//!
//! Which agents workers can run is not here: it is `config.toml` in the
//! account's nit config directory, read at each spawn.

use std::env;
use std::path::PathBuf;

use nit_core::paths;

use crate::linear::client::LINEAR_API_URL;

#[derive(Debug, Clone)]
pub struct Environment {
    pub data_dir: PathBuf,
    pub socket: PathBuf,
    pub mux: String,
    pub mux_server: Option<String>,
    pub linear_url: String,
    pub pickup_interval_secs: u64,
    pub log_level: tracing::Level,
}

#[derive(Debug, thiserror::Error)]
pub enum EnvironmentError {
    #[error("could not work out where to keep nit's data: set NIT_DATA_DIR or HOME")]
    NoDataDir,
}

impl Environment {
    pub fn from_env() -> Result<Self, EnvironmentError> {
        let set = |name: &str| env::var(name).ok().filter(|v| !v.is_empty());
        let data_dir = paths::data_dir().ok_or(EnvironmentError::NoDataDir)?;
        let socket = paths::socket_path().ok_or(EnvironmentError::NoDataDir)?;
        let log_level = set("LOG_LEVEL")
            .and_then(|l| l.parse().ok())
            .unwrap_or(tracing::Level::INFO);
        Ok(Self {
            data_dir,
            socket,
            mux: set("NIT_MUX").unwrap_or_else(|| "rex".to_string()),
            mux_server: set("NIT_MUX_SERVER"),
            pickup_interval_secs: set("NIT_PICKUP_INTERVAL")
                .and_then(|s| s.parse().ok())
                .unwrap_or(60),
            linear_url: set("NIT_LINEAR_URL").unwrap_or_else(|| LINEAR_API_URL.to_string()),
            log_level,
        })
    }

    /// The SQLite file: `<data_dir>/nit.db`.
    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join("nit.db")
    }
}
