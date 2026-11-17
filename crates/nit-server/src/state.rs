//! The shared handle passed to every handler and service. Cheap to clone:
//! everything inside is a pool, an `Arc`, or small.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use nit_api::{auth, docs, server};

use crate::config::{AuthConfig, Config};
use crate::db::Database;
use crate::server::http::auth::device::DeviceStore;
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
    pub auth: Arc<AuthConfig>,
    pub listen_address: SocketAddr,
    /// Every procedure, served raw over `/rpc`.
    pub procedures: ProcedureRegistry,
    /// The same procedures, the catalogued ones, as MCP tools over `/mcp`.
    pub mcp: McpServer,
    /// Device logins waiting to be approved in a browser.
    pub device: DeviceStore,
    /// For calls out (Google's token endpoint). Bounded, so a stalled
    /// upstream can't hold a request handler forever.
    pub http: reqwest::Client,
}

impl AppState {
    pub fn new(config: &Config, db: Database) -> Self {
        Self::with_auth(config.auth.clone(), config.listen_address, db)
    }

    pub fn with_auth(auth: AuthConfig, listen_address: SocketAddr, db: Database) -> Self {
        let procedures = procedures::registry();
        let mcp = McpServer::new(procedures.clone(), MCP_CATALOGUE);
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .expect("http client builds");
        Self {
            db,
            auth: Arc::new(auth),
            listen_address,
            procedures,
            mcp,
            device: DeviceStore::new(),
            http,
        }
    }
}
