//! Shared application state.

use std::fs;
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
use crate::linear::{KeyError, Linear};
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
    threads::ls::NAME,
    threads::get::NAME,
    threads::say::NAME,
    threads::close::NAME,
    linear::issue_get::NAME,
    linear::issue_ls::NAME,
    linear::issue_new::NAME,
    linear::issue_set::NAME,
    server::info::NAME,
    repos::ls::NAME,
    repos::issues::NAME,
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
    /// Linear, with nit's key: the daemon's `LINEAR_API_KEY` if it was
    /// started with one, else the file the config names, read now (so a
    /// new key needs no restart).
    pub async fn linear(&self) -> Result<Linear, KeyError> {
        if let Some(key) = &self.environment.linear_key {
            return Ok(Linear::new(&self.environment.linear_url, key));
        }
        let config = self.config().await?;
        let path = config
            .linear_key_file()
            .ok_or(KeyError::None)?
            .to_path_buf();
        let read = fs::read_to_string(&path).map_err(|error| KeyError::Unreadable {
            path: path.clone(),
            error,
        })?;
        let key = read.trim();
        if key.is_empty() {
            return Err(KeyError::Empty(path));
        }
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
