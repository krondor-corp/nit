//! Setting a worktree up, and taking it down: the side effects.
//!
//! Setup has phases — the worktree, then, if an agent was asked for, its
//! session — and each can fail. A failure is recorded on the worktree
//! with what was said, and whatever had been made is kept so it can be
//! looked at.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio::task::spawn_blocking;

use nit_api::worktrees::{Phase, WorktreeState};
use nit_core::checkout::{Checkout, CheckoutError, CreateOptions, Setup, WORKTREES_DIR};
use nit_core::config::{Config, Harness, Home, Hooks, Mcp, Provider, Session};
use nit_core::names::{AgentName, Branch, HarnessName, RepoName};
use nit_core::paths::AppPaths;
use uuid::Uuid;

use super::run::AgentRun;
use super::session::SessionFiles;
use super::worktree::Worktree;
use crate::mux::Launch;
use crate::state::AppState;
use crate::steps::Transcript;
use crate::tasks::SetUpWorktree;

/// What a worktree is being set up for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Want {
    /// The worktree, and nothing in it.
    Worktree,
    /// An agent's session in it, told `prompt` as it starts: its task, or
    /// the threads it is given as it is resumed. Carried by the job, not
    /// kept: what it was told is in its threads.
    Agent { prompt: Option<String> },
}

#[derive(Debug, thiserror::Error)]
pub enum RemoveError {
    #[error("`{0}` is still being set up: wait for it to start or fail, or remove it anyway with --force")]
    Starting(String),
    #[error("could not end the session: {0}")]
    Session(String),
    #[error("{0}\nto remove it anyway, discarding what is in it: --force")]
    Checkout(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// An agent chosen for a worker: its name, its harness, and the line
/// that starts it.
struct Chosen {
    name: AgentName,
    harness: HarnessName,
    line: String,
    provider: Provider,
    bin: String,
    config_dir: Option<PathBuf>,
    key_file: Option<PathBuf>,
    model: Option<String>,
}

impl Chosen {
    /// The agent a worker runs. The nearest name that is set wins: the
    /// spawn's, the repo's in the config, its profile's, then the
    /// machine's default. Its
    /// harness is run, to see that it is there and new enough.
    fn choose(
        paths: &AppPaths,
        repo: &RepoName,
        spawn: Option<&AgentName>,
    ) -> Result<Self, String> {
        let agents = Config::load_from(&paths.config_file()).map_err(|e| e.to_string())?;
        let name = spawn.unwrap_or_else(|| agents.agent_in(repo)).clone();
        let agent = agents.get(&name).map_err(|e| e.to_string())?;
        let harness = agents.harness_of(agent);
        startable(harness, paths).map_err(|e| format!("agent `{name}`: {e}"))?;
        Ok(Self {
            line: agents.line(agent),
            provider: harness.provider(),
            bin: harness.bin().to_string(),
            config_dir: harness.config_dir().map(Path::to_path_buf),
            key_file: harness.key_file().map(Path::to_path_buf),
            harness: agent.harness().clone(),
            model: agent.model().map(str::to_string),
            name,
        })
    }
}

/// That an agent can be started in `harness`: it is installed, new
/// enough, has its API key if it runs by one, and has nit's hooks as
/// this nit writes them; and nit's MCP server, if a session of it can't
/// be given that by itself. Runs the program.
fn startable(harness: &Harness, paths: &AppPaths) -> Result<(), String> {
    harness.check().map_err(|e| e.to_string())?;
    harness.key().map_err(|e| e.to_string())?;
    Hooks::require_current(harness).map_err(|e| e.to_string())?;
    match harness.provider().mcp_words() {
        Some(_) => Ok(()),
        None => Mcp::require_current(harness, paths).map_err(|e| e.to_string()),
    }
}

/// That a worker could be started now: the one it was started as, if it
/// has been, else the agent it would get. Blocking. What a spawn asks
/// before it makes anything.
pub fn check_start(
    paths: &AppPaths,
    repo: &RepoName,
    run: Option<&AgentRun>,
    named: Option<&AgentName>,
) -> Result<(), String> {
    match run {
        Some(run) => {
            startable(&run.harness(), paths).map_err(|e| format!("agent `{}`: {e}", run.agent))
        }
        None => Chosen::choose(paths, repo, named).map(|_| ()),
    }
}

/// What a new worker in `repo` would be started with: the agent `named`,
/// else the repo's, else the default, its harness checked startable.
/// Blocking: runs the harness's program.
pub fn choose_run(
    paths: &AppPaths,
    repo: &RepoName,
    named: Option<&AgentName>,
) -> Result<AgentRun, String> {
    let chosen = Chosen::choose(paths, repo, named)?;
    Ok(AgentRun {
        agent: chosen.name.to_string(),
        harness: chosen.harness.to_string(),
        provider: chosen.provider,
        bin: chosen.bin,
        config_dir: chosen.config_dir,
        key_file: chosen.key_file,
        line: chosen.line,
        model: chosen.model,
    })
}

/// A failed worktree phase: what to say, and whether a worktree was made
/// anyway.
struct Unmade {
    error: String,
    kept: bool,
}

impl Worktree {
    /// Set this worktree up from the phase it is at: make it if that is
    /// still to do, then start its agent if one is wanted. Run by the
    /// [`SetUpWorktree`](crate::tasks::SetUpWorktree) job. A failed phase
    /// is the outcome, recorded on the row; only failing to record it is
    /// an error.
    pub async fn set_up(mut self, want: Want, state: &AppState) -> Result<(), sqlx::Error> {
        if self.phase() == Some(Phase::Worktree) && !self.make(state).await? {
            return Ok(());
        }
        match want {
            Want::Worktree => self.ready(&state.db).await,
            Want::Agent { prompt } => self.start_agent(prompt.as_deref(), state).await,
        }
    }

    /// What its diff is from, as asked: its own base, else its repo's in
    /// the config. None: the repo's default branch (`Checkout::base`).
    pub async fn asked_base(&self, state: &AppState) -> Option<String> {
        if let Some(base) = self.base() {
            return Some(base.to_string());
        }
        let config = state.config().await.ok()?;
        config.repo(self.repo()).base
    }

    /// Hand this worktree's setup to a job. A worktree whose setup could
    /// not be queued has failed: nothing would ever set it up.
    pub async fn queue_set_up(&mut self, want: Want, state: &AppState) -> Result<(), sqlx::Error> {
        let job = SetUpWorktree {
            worktree: self.id(),
            want,
        };
        if let Err(e) = state.tasks.push(job).await {
            self.fail(&e.to_string(), &state.db).await?;
        }
        Ok(())
    }

    /// The worktree phase. Whether it was made; if not, the failure is
    /// recorded.
    async fn make(&mut self, state: &AppState) -> Result<bool, sqlx::Error> {
        let db = &state.db;
        let root = self.repo_path().to_path_buf();
        let branch = self.branch().clone();
        let base = self.base().map(str::to_string);
        let setup = match state.config().await {
            Ok(config) => config.repo(self.repo()).setup(),
            Err(e) => {
                self.fail(&e.to_string(), db).await?;
                return Ok(false);
            }
        };
        // A worktree already claimed is one a setup cut short was making:
        // it is finished, not made again.
        let resuming = self.path().is_some();
        // Claimed before it is made: if the daemon stops mid-setup, the
        // half-made worktree is still nit's to remove, and to resume.
        let path = root.join(WORKTREES_DIR).join(branch.as_str());
        self.claim(Some(&path), db).await?;
        let made =
            spawn_blocking(move || Self::check_out(&root, &branch, base, setup, resuming)).await;
        match made {
            Ok(Ok(path)) => {
                self.claim(Some(&path), db).await?;
                Ok(true)
            }
            Ok(Err(unmade)) => {
                if !unmade.kept {
                    // Nothing was made: whatever is at that path is not
                    // nit's.
                    self.claim(None, db).await?;
                }
                self.fail(&unmade.error, db).await?;
                Ok(false)
            }
            Err(e) => {
                self.fail(&format!("setup stopped: {e}"), db).await?;
                Ok(false)
            }
        }
    }

    /// Blocking: git, file copies, and the repo's `on_create`, which can
    /// take minutes.
    fn check_out(
        root: &Path,
        branch: &Branch,
        base: Option<String>,
        setup: Setup,
        resuming: bool,
    ) -> Result<PathBuf, Unmade> {
        let nothing_made = |e: CheckoutError| Unmade {
            error: e.to_string(),
            kept: false,
        };
        let repo = Checkout::discover(root).map_err(nothing_made)?;
        let options = CreateOptions {
            base,
            setup,
            no_setup: false,
        };
        let made = if resuming {
            repo.resume_worktree(branch, &options)
        } else {
            repo.add_worktree(branch, &options)
        };
        match made {
            Ok(created) => Ok(created.path),
            // The checkout exists; only its setup failed.
            Err(CheckoutError::OnCreate { status, output, .. }) => Err(Unmade {
                error: format!("on_create failed ({status})\n{output}"),
                kept: true,
            }),
            Err(e) => Err(nothing_made(e)),
        }
    }

    /// The session phase: the worker's agent, as it was started if it has
    /// been (resumed in its session), else chosen now (in a new one); then
    /// what its session reads, and the session, in the worktree.
    async fn start_agent(
        &mut self,
        prompt: Option<&str>,
        state: &AppState,
    ) -> Result<(), sqlx::Error> {
        let db = &state.db;
        self.enter(Phase::Session, db).await?;
        let Some(cwd) = self.path().map(Path::to_path_buf) else {
            return self.fail("there is no worktree to start it in", db).await;
        };
        let (run, session) = match (self.run(), self.harness_session()) {
            (Some(run), Some(id)) => {
                let harness = run.harness();
                let paths = state.paths.clone();
                let ready = spawn_blocking(move || startable(&harness, &paths))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                if let Err(error) = ready {
                    return self
                        .fail(&format!("agent `{}`: {error}", run.agent), db)
                        .await;
                }
                let id = id.to_string();
                // A session never used was never the harness's: it is
                // started again, under the same id.
                let session = match self.session_used() {
                    true => Session::Resume(id),
                    false => Session::New(id),
                };
                (run, session)
            }
            _ => {
                let paths = state.paths.clone();
                let repo = self.repo().clone();
                let named = self.agent().cloned();
                let run = spawn_blocking(move || choose_run(&paths, &repo, named.as_ref()))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                let run = match run {
                    Ok(run) => run,
                    Err(error) => return self.fail(&error, db).await,
                };
                let id = Uuid::new_v4();
                self.record_run(&run, id, db).await?;
                (run, Session::New(id.to_string()))
            }
        };

        // A worker in a home is told whose it is, and given its profile's
        // other directories, as the config says now.
        let home = match self.home_of() {
            Some(profile) => match state.config().await {
                Ok(config) => config.profile(profile).ok().and_then(|p| p.home().cloned()),
                Err(e) => return self.fail(&e.to_string(), db).await,
            },
            None => None,
        };
        let files = SessionFiles::of(self, state);
        if let Err(error) = files.write(self, &run.harness(), &cwd, home.as_ref(), state) {
            return self.fail(&error, db).await;
        }
        let dirs = home.as_ref().map(Home::dirs).unwrap_or_default();
        let line = files.line(&run.line, run.provider, &session, &cwd, dirs, prompt);
        let launch = Launch {
            group: &self.group(),
            label: self.branch().as_str(),
            cwd: &cwd,
            command: &line,
        };
        match state.mux.start(&launch).await {
            Ok(session) => self.started(state.mux.name(), &session, db).await,
            Err(e) => {
                files.remove();
                self.fail(&e.to_string(), db).await
            }
        }
    }

    /// The system prompt its session was started with.
    pub fn system_prompt(&self, state: &AppState) -> Result<String, String> {
        SessionFiles::of(self, state)
            .system_prompt()
            .map_err(|e| format!("worker {}: its system prompt: {e}", self.id()))
    }

    /// Take this worktree down: its agent's session if it has one, the
    /// worktree, its row. (In a home, its session and row: the directory
    /// is its profile's, and stays, forced or not.) The branch is kept. A worktree with changes in
    /// it is refused unless `force`, and then nothing has been removed
    /// but the session. One still being set up is refused too, unless
    /// `force`: a setup that hangs, or that nothing is running any more,
    /// must not keep it for good.
    pub async fn remove(self, force: bool, state: &AppState) -> Result<(), RemoveError> {
        if self.state() == WorktreeState::Starting && !force {
            return Err(RemoveError::Starting(self.branch().to_string()));
        }
        // Held while it comes down, so that nothing resumes an agent in
        // it between its session ending and its row going (a thread
        // delivered at that moment would).
        self.hold_for_removal(&state.db).await?;
        let kept = self.clone();
        let removed = self.take_down(force, state).await;
        if removed.is_err() {
            kept.release_from_removal(&state.db).await?;
        }
        removed
    }

    async fn take_down(self, force: bool, state: &AppState) -> Result<(), RemoveError> {
        if let Some(session) = self.session() {
            if self.mux() == Some(state.mux.name()) {
                state
                    .mux
                    .kill(session)
                    .await
                    .map_err(|e| RemoveError::Session(e.to_string()))?;
            }
        }
        // Its session is over: its transcript is kept.
        Transcript::keep(&mut self.clone(), state).await;
        // nit never removes a home, whichever worker in it ends: it is
        // the profile's own directory, and no worktree of anything.
        if self.path().is_some() && self.home_of().is_none() {
            let root = self.repo_path().to_path_buf();
            let branch = self.branch().clone();
            let removed = spawn_blocking(move || {
                let repo = Checkout::discover(&root)?;
                match repo.remove_worktree(&branch, force) {
                    // Already removed by hand.
                    Ok(_) | Err(CheckoutError::NotFound(_)) => Ok(()),
                    Err(e) => Err(e),
                }
            })
            .await;
            match removed {
                Ok(Ok(())) => {}
                Ok(Err(e)) => return Err(RemoveError::Checkout(e.to_string())),
                Err(e) => return Err(RemoveError::Checkout(e.to_string())),
            }
        }
        Transcript::forget(&self, state);
        SessionFiles::of(&self, state).remove();
        // Its snapshots are kept: its threads' diffs are drawn from them.
        // `repo_prune` lets them go.
        self.delete(&state.db).await?;
        Ok(())
    }
}
