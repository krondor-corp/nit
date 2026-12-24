//! Shared application state.

use std::fs;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use tokio::sync::{Mutex, Notify};
use tokio::task::spawn_blocking;
use uuid::Uuid;

use nit_core::config::{Config, ConfigError, Profile};
use nit_core::names::{ProfileName, RepoName, TeamKey};
use nit_core::paths::AppPaths;

use nit_api::{agents, linear, repos, schedules, server, threads, worktrees};

use crate::database::Database;
use crate::environment::Environment;
use crate::linear::{Linear, ProfileError};
use crate::mux::Multiplexer;
use crate::repos::Declarations;
use crate::server::http::mcp::McpServer;
use crate::server::procedures::{self, ProcedureRegistry};
use crate::steps::Reading;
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
    schedules::new::NAME,
    schedules::ls::NAME,
    schedules::rm::NAME,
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
    /// Held by a pickup from its survey to its last spawn, so two never
    /// overlap (see [`crate::pickup::Survey::pick_up`]).
    pub picking_up: Arc<Mutex<()>>,
    /// Held while a worker's transcript is read, one reader at a time.
    pub reading: Reading,
    /// How each repo the config declares stands.
    pub declared: Declarations,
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
            picking_up: Arc::new(Mutex::new(())),
            reading: Reading::default(),
            declared: Declarations::default(),
            procedures,
            mcp,
        }
    }

    /// The machine's config, as the file says now: an edit needs no
    /// restart. Reading it runs nothing, but it is file work, so it is
    /// done off the async threads.
    /// Linear with `profile`'s key, read now from its `key_file` (so a
    /// new key needs no restart).
    pub async fn linear(&self, profile: &Profile) -> Result<Linear, ProfileError> {
        let path = profile.key_file().to_path_buf();
        let read = fs::read_to_string(&path).map_err(|error| ProfileError::Unreadable {
            path: path.clone(),
            error,
        })?;
        let key = read.trim();
        if key.is_empty() {
            return Err(ProfileError::Empty(path));
        }
        Ok(Linear::new(&self.environment.linear_url, key))
    }

    /// Linear for an issue of `team` worked in `repo`: in a profile's
    /// home, that profile's, whatever its team; else the profile of
    /// the repo's projects (those in `team` first, where they are in more
    /// than one), else as for an issue of `team` alone.
    pub async fn linear_in_repo(
        &self,
        repo: &RepoName,
        team: &TeamKey,
    ) -> Result<Linear, ProfileError> {
        let config = self.config().await?;
        if let Some(profile) = config.home_at(repo) {
            return self.linear(profile).await;
        }
        let projects = config.projects_in(repo);
        let in_team: Vec<_> = projects.iter().filter(|p| &p.team == team).collect();
        let candidates: Vec<&Profile> = match in_team.is_empty() {
            true => projects.iter().map(|p| &p.profile).collect(),
            false => in_team.iter().map(|p| &p.profile).collect(),
        };
        let mut profiles: Vec<&Profile> = Vec::new();
        for profile in candidates {
            if !profiles.contains(&profile) {
                profiles.push(profile);
            }
        }
        match profiles.as_slice() {
            [one] => self.linear(one).await,
            _ => self.linear_for_team(team, None).await,
        }
    }

    /// Linear for an issue of `team`, which names no repo: the profile
    /// `named`, else the only one, else the one the config puts a team of
    /// that key in, else the one whose workspace has one. Where two have,
    /// it is refused, naming them.
    pub async fn linear_for_team(
        &self,
        team: &TeamKey,
        named: Option<&ProfileName>,
    ) -> Result<Linear, ProfileError> {
        let config = self.config().await?;
        if let Some(name) = named {
            return self.linear(config.profile(name)?).await;
        }
        match config.profiles() {
            [] => return Err(ProfileError::None),
            [only] => return self.linear(only).await,
            _ => {}
        }
        let mut placed = config.profiles_with_team(team);
        if placed.is_empty() {
            for profile in config.profiles() {
                let linear = self.linear(profile).await?;
                let has = linear
                    .has_team(team)
                    .await
                    .map_err(|error| ProfileError::Asking {
                        team: team.clone(),
                        error,
                    })?;
                if has {
                    placed.push(profile);
                }
            }
        }
        let each = |profiles: &[&Profile]| {
            profiles
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        match placed.as_slice() {
            [one] => self.linear(one).await,
            [] => Err(ProfileError::NoTeam {
                team: team.clone(),
                profiles: each(&config.profiles().iter().collect::<Vec<_>>()),
            }),
            several => Err(ProfileError::Ambiguous {
                team: team.clone(),
                profiles: each(several),
            }),
        }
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
