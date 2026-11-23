//! The shared handle passed to every handler and service. Cheap to clone:
//! everything inside is a pool, an `Arc`, or small.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use nit_api::{auth, docs, repos, server, workers};

use crate::db::Database;
use crate::mux::Multiplexer;
use crate::server::http::mcp::McpServer;
use crate::server::procedures::{self, ProcedureRegistry};

/// The procedures exposed to agents as MCP tools: an opt-in subset of the
/// registry. Everything in the registry is callable over `/rpc`; only
/// what is named here is advertised and callable over `/mcp`.
///
/// NOTE(canonical): making a procedure an agent tool is adding its name
/// here, nothing else.
pub const MCP_CATALOGUE: &[&str] = &[
    auth::whoami::NAME,
    server::info::NAME,
    docs::ls::NAME,
    docs::cat::NAME,
    docs::write::NAME,
    docs::edit::NAME,
    docs::rm::NAME,
    docs::history::NAME,
    repos::ls::NAME,
    workers::ls::NAME,
];

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub listen_address: SocketAddr,
    /// Where the server keeps its own files, absolute.
    pub data_dir: PathBuf,
    /// Where workers' sessions are started.
    pub mux: Arc<dyn Multiplexer>,
    /// What a worker's session runs when neither the spawn nor the repo
    /// says, if the operator set one.
    pub agent_command: Option<String>,
    /// Every procedure, served raw over `/rpc`.
    pub procedures: ProcedureRegistry,
    /// The same procedures, the catalogued ones, as MCP tools over `/mcp`.
    pub mcp: McpServer,
}

impl AppState {
    pub fn new(
        listen_address: SocketAddr,
        db: Database,
        data_dir: PathBuf,
        mux: Arc<dyn Multiplexer>,
    ) -> Self {
        let procedures = procedures::registry();
        let mcp = McpServer::new(procedures.clone(), MCP_CATALOGUE);
        Self {
            db,
            listen_address,
            data_dir,
            mux,
            agent_command: None,
            procedures,
            mcp,
        }
    }

    /// The same state, with the operator's default agent command.
    pub fn with_agent_command(mut self, command: Option<String>) -> Self {
        self.agent_command = command;
        self
    }

    /// Where a session on this machine reaches the server.
    pub fn server_url(&self) -> String {
        let address = self.listen_address;
        if address.ip().is_unspecified() {
            format!("http://127.0.0.1:{}", address.port())
        } else {
            format!("http://{address}")
        }
    }
}
