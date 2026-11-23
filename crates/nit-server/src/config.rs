//! Server configuration, from the environment.
//!
//! | Variable | Meaning | Default |
//! |---|---|---|
//! | `LISTEN_ADDRESS` | Where to listen | `127.0.0.1:7410` |
//! | `NIT_DATA_DIR` | Where the database lives | `./data` |
//! | `NIT_MUX` | The multiplexer workers' sessions go in: `rex` or `tmux` | `rex` |
//! | `NIT_MUX_SERVER` | Which of its servers: Rex's `--server`, tmux's `-L` socket | the account's own |
//! | `NIT_AGENT_COMMAND` | What a worker's session runs when neither the spawn nor the repo says | `claude` |
//! | `LOG_LEVEL` | `trace` … `error` | `info` |
//!
//! There is nothing to configure about sign-in: callers hold keys minted
//! with `nit-server key create`.

use std::env;
use std::net::{AddrParseError, SocketAddr};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub listen_address: SocketAddr,
    pub data_dir: PathBuf,
    pub mux: String,
    pub mux_server: Option<String>,
    pub agent_command: Option<String>,
    pub log_level: tracing::Level,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("invalid LISTEN_ADDRESS: {0}")]
    InvalidAddress(#[from] AddrParseError),
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let listen_address: SocketAddr = env::var("LISTEN_ADDRESS")
            .unwrap_or_else(|_| "127.0.0.1:7410".to_string())
            .parse()?;
        let data_dir = PathBuf::from(env::var("NIT_DATA_DIR").unwrap_or_else(|_| "data".into()));
        let mux = env::var("NIT_MUX").unwrap_or_else(|_| "rex".to_string());
        let mux_server = env::var("NIT_MUX_SERVER").ok().filter(|s| !s.is_empty());
        let agent_command = env::var("NIT_AGENT_COMMAND")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let log_level = env::var("LOG_LEVEL")
            .ok()
            .and_then(|l| l.parse().ok())
            .unwrap_or(tracing::Level::INFO);
        Ok(Self {
            listen_address,
            data_dir,
            mux,
            mux_server,
            agent_command,
            log_level,
        })
    }

    /// The SQLite file: `<data_dir>/nit.db`.
    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join("nit.db")
    }
}
