//! Shared application state.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use tokio::sync::Notify;
use tokio::task::spawn_blocking;
use uuid::Uuid;

use nit_core::config::{Config, ConfigError};
use nit_core::paths::AppPaths;

use nit_api::{agents, linear, repos, server, threads, worktrees};

use crate::database::Database;
use crate::environment::Environment;
use crate::linear::{Linear, NoKey};
use crate::mux::Multiplexer;
use crate::server::http::mcp::McpServer;
use crate::server::procedures::{self, ProcedureRegistry};
use crate::tasks::TaskProducer;

/// NOTE(canonical): the procedures an agent is offered as MCP tools.
/// Everything registered is callable over `/rpc`; a tool is only shown
/// to agents if it is named here. A procedure that changes or destroys
/// something goes in deliberately, never by default.
pub const MCP_CATALOGUE: &[&str] = &[
    agents::ls::NAME,
    threads::get::NAME,
    threads::reply::NAME,
    threads::resolve::NAME,
    threads::ignore::NAME,
    threads::escalate::NAME,
    linear::issue_get::NAME,
    linear::issue_ls::NAME,
    server::info::NAME,
    repos::ls::NAME,
    worktrees::ls::NAME,
];

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    /// Where nit's files are.
    pub paths: Arc<AppPaths>,
    /// What the daemon was started with.
    pub environment: Arc<Environment>,
    pub started_at: DateTime<Utc>,
    /// This run of the daemon: what its job workers are named by.
    pub run: Uuid,
    /// Where workers' sessions are started.
    pub mux: Arc<dyn Multiplexer>,
    /// Told when the daemon has been asked to stop.
    pub stop: Arc<Notify>,
    /// Enqueues background jobs.
    pub tasks: TaskProducer,
    /// Every procedure, served raw over `/rpc`.
    pub procedures: ProcedureRegistry,
    /// The same procedures, the catalogued ones, as MCP tools over `/mcp`.
    pub mcp: McpServer,
}

impl AppState {
    pub fn new(
        db: Database,
        paths: AppPaths,
        environment: Environment,
        mux: Arc<dyn Multiplexer>,
    ) -> Self {
        let procedures = procedures::registry();
        let mcp = McpServer::new(procedures.clone(), MCP_CATALOGUE);
        Self {
            tasks: TaskProducer::new(db.clone()),
            db,
            paths: Arc::new(paths),
            environment: Arc::new(environment),
            started_at: Utc::now(),
            run: Uuid::new_v4(),
            mux,
            stop: Arc::new(Notify::new()),
            procedures,
            mcp,
        }
    }

    /// The machine's config, as the file says now: an edit needs no
    /// restart. Reading it runs nothing, but it is file work, so it is
    /// done off the async threads.
    /// Linear, with the daemon's key.
    pub fn linear(&self) -> Result<Linear, NoKey> {
        let key = self.environment.linear_key.as_deref().ok_or(NoKey)?;
        Ok(Linear::new(&self.environment.linear_url, key))
    }

    pub async fn config(&self) -> Result<Config, ConfigError> {
        let path = self.paths.config_file();
        spawn_blocking(move || Config::load_from(&path))
            .await
            .unwrap_or_else(|e| {
                Err(ConfigError::Invalid {
                    path: self.paths.config_file(),
                    msg: e.to_string(),
                })
            })
    }
}
