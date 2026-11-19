//! The shared handle passed to every handler and service. Cheap to clone:
//! everything inside is a pool, an `Arc`, or small.

use std::net::SocketAddr;

use nit_api::{auth, docs, server};

use crate::db::Database;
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
];

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub listen_address: SocketAddr,
    /// Every procedure, served raw over `/rpc`.
    pub procedures: ProcedureRegistry,
    /// The same procedures, the catalogued ones, as MCP tools over `/mcp`.
    pub mcp: McpServer,
}

impl AppState {
    pub fn new(listen_address: SocketAddr, db: Database) -> Self {
        let procedures = procedures::registry();
        let mcp = McpServer::new(procedures.clone(), MCP_CATALOGUE);
        Self {
            db,
            listen_address,
            procedures,
            mcp,
        }
    }
}
