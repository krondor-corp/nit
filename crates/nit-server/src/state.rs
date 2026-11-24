//! Shared application state.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use tokio::sync::Notify;

use nit_api::{agents, auth, linear, repos, server, worktrees};

use crate::db::Database;
use crate::mux::Multiplexer;
use crate::server::http::mcp::McpServer;
use crate::server::procedures::{self, ProcedureRegistry};

/// NOTE(canonical): the procedures an agent is offered as MCP tools.
/// Everything registered is callable over `/rpc`; a tool is only shown
/// to agents if it is named here. A procedure that changes or destroys
/// something goes in deliberately, never by default.
pub const MCP_CATALOGUE: &[&str] = &[
    auth::whoami::NAME,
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
    /// The unix socket the account's own commands call.
    pub socket: PathBuf,
    /// The TCP address it also listens on, if any.
    pub listen_address: Option<SocketAddr>,
    /// The machine's `config.toml`: what workers can run.
    pub config_file: PathBuf,
    /// The account's own briefing for workers, if it has written one.
    pub briefing_file: PathBuf,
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
}
