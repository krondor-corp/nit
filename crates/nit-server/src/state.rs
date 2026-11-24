//! Shared application state.

use std::path::PathBuf;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use tokio::sync::Notify;
use tokio::task::spawn_blocking;

use nit_core::config::{Config, ConfigError};

use nit_api::{agents, linear, repos, server, worktrees};

use crate::database::Database;
use crate::mux::Multiplexer;
use crate::server::http::mcp::McpServer;
use crate::server::procedures::{self, ProcedureRegistry};

/// NOTE(canonical): the procedures an agent is offered as MCP tools.
/// Everything registered is callable over `/rpc`; a tool is only shown
/// to agents if it is named here. A procedure that changes or destroys
/// something goes in deliberately, never by default.
pub const MCP_CATALOGUE: &[&str] = &[
    agents::ls::NAME,
    linear::issue_get::NAME,
    linear::issue_ls::NAME,
    server::info::NAME,
    repos::ls::NAME,
    worktrees::ls::NAME,
];

/// Where the daemon is and what it was started with.
#[derive(Debug, Clone)]
pub struct Place {
    /// Where the daemon keeps its own files, absolute.
    pub data_dir: PathBuf,
    /// The unix socket commands call.
    pub socket: PathBuf,
    /// The machine's `config.toml`: what workers can run.
    pub config_file: PathBuf,
    /// The account's own system prompt for workers, if it has written one.
    pub system_prompt_file: PathBuf,
    pub started_at: DateTime<Utc>,
    /// Where Linear's API is.
    pub linear_url: String,
    /// How often pickup looks for issues.
    pub pickup_interval_secs: u64,
}

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub place: Arc<Place>,
    /// Where workers' sessions are started.
    pub mux: Arc<dyn Multiplexer>,
    /// Told when the daemon has been asked to stop.
    pub stop: Arc<Notify>,
    /// Every procedure, served raw over `/rpc`.
    pub procedures: ProcedureRegistry,
    /// The same procedures, the catalogued ones, as MCP tools over `/mcp`.
    pub mcp: McpServer,
}

impl AppState {
    pub fn new(db: Database, place: Place, mux: Arc<dyn Multiplexer>) -> Self {
        let procedures = procedures::registry();
        let mcp = McpServer::new(procedures.clone(), MCP_CATALOGUE);
        Self {
            db,
            place: Arc::new(place),
            mux,
            stop: Arc::new(Notify::new()),
            procedures,
            mcp,
        }
    }

    /// The machine's config, as the file says now: an edit needs no
    /// restart. Reading it runs nothing, but it is file work, so it is
    /// done off the async threads.
    pub async fn config(&self) -> Result<Config, ConfigError> {
        let path = self.place.config_file.clone();
        spawn_blocking(move || Config::load_from(&path))
            .await
            .unwrap_or_else(|e| {
                Err(ConfigError::Invalid {
                    path: self.place.config_file.clone(),
                    msg: e.to_string(),
                })
            })
    }
}
