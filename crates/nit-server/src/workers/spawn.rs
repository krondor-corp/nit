//! Setting a worker up, and taking it down.
//!
//! Setup has phases — the worktree, then the session — and each can
//! fail. A failure is recorded on the worker with what was said, and
//! whatever had been made is kept so it can be looked at.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tokio::task::spawn_blocking;
use uuid::Uuid;

use nit_api::workers::{Phase, WorkerState};
use nit_core::agents::sh_quote as quoted;
use nit_core::repo::WORKTREES_DIR;
use nit_core::worktree::{self, CreateOptions};
use nit_core::{Agents, AgentsError, Repo as Checkout, WorktreeError};

use super::Worker;
use crate::auth::ApiKey;
use crate::mux::Launch;
use crate::state::AppState;

/// An agent chosen for a worker: its name, and the line that starts it.
struct Chosen {
    name: String,
    line: String,
}

/// The agent a worker runs. The nearest name that is set wins: the
/// spawn's, the repo's `nit.toml`, then the machine's default. Its
/// harness is run, to see that it is there and new enough.
fn choose(agents: &Path, spawn: Option<&str>, repo: Option<&str>) -> Result<Chosen, String> {
    let agents = Agents::load_from(agents).map_err(|e| e.to_string())?;
    let name = spawn.or(repo).unwrap_or(agents.default_name());
    let agent = agents.get(name).map_err(|e| e.to_string())?;
    agents
        .harness_of(agent)
        .check()
        .map_err(|e| format!("agent `{name}`: {e}"))?;
    Ok(Chosen {
        name: name.to_string(),
        line: agents.line(agent),
    })
}

/// The agents on this machine, as the file says now: an edit needs no
/// restart.
pub async fn load_agents(state: &AppState) -> Result<Agents, AgentsError> {
    let path = state.place.agents_file.clone();
    spawn_blocking(move || Agents::load_from(&path))
        .await
        .unwrap_or_else(|e| {
            Err(AgentsError::Invalid {
                path: state.place.agents_file.clone(),
                msg: e.to_string(),
            })
        })
}

/// The worktree phase's result: where it is, and the agent the repo
/// names if it names one.
struct Prepared {
    path: PathBuf,
    agent: Option<String>,
}

/// A failed worktree phase: what to say, and whether a worktree was made
/// anyway.
struct Unprepared {
    error: String,
    kept: bool,
}

/// Set `worker` up: make its worktree, then start its session. Never
/// fails as a function: the outcome is the worker's row.
pub async fn run(state: AppState, mut worker: Worker) {
    if let Err(e) = set_up(&state, &mut worker).await {
        tracing::error!("could not record the state of {}: {e}", worker.label());
    }
}

async fn set_up(state: &AppState, worker: &mut Worker) -> Result<(), sqlx::Error> {
    let db = &state.db;

    let root = worker.repo_path().to_path_buf();
    let branch = worker.branch().to_string();
    let base = worker.base().map(str::to_string);
    // Claimed before it is made: if the server stops mid-setup, the
    // half-made worktree is still this worker's to remove.
    let path = root.join(WORKTREES_DIR).join(&branch);
    worker.claim_worktree(db, Some(&path)).await?;
    let prepared = spawn_blocking(move || prepare(&root, &branch, base)).await;
    let prepared = match prepared {
        Ok(Ok(prepared)) => prepared,
        Ok(Err(unprepared)) => {
            if !unprepared.kept {
                // Nothing was made: whatever is at that path is not ours.
                worker.claim_worktree(db, None).await?;
            }
            return worker.fail(db, &unprepared.error).await;
        }
        Err(e) => return worker.fail(db, &format!("setup stopped: {e}")).await,
    };
    worker.claim_worktree(db, Some(&prepared.path)).await?;

    worker.enter(db, Phase::Session).await?;
    let agents = state.place.agents_file.clone();
    let named = worker.agent().map(str::to_string);
    let chosen =
        spawn_blocking(move || choose(&agents, named.as_deref(), prepared.agent.as_deref()))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
    let chosen = match chosen {
        Ok(chosen) => chosen,
        Err(error) => return worker.fail(db, &error).await,
    };
    worker.choose_agent(db, &chosen.name).await?;
    let command = chosen.line;
    let name = format!("worker:{}/{}", worker.repo(), worker.branch());
    let (key, token) = ApiKey::mint(db, &name).await?;
    let env = env_file(state, worker.id());
    let started = match write_env(&env, &state.place.socket, &token, worker.id()) {
        Ok(()) => {
            let line = session_line(&env, &command, worker.prompt());
            state
                .mux
                .start(&Launch {
                    group: &worker.group(),
                    label: worker.branch(),
                    cwd: &prepared.path,
                    command: &line,
                })
                .await
                .map_err(|e| e.to_string())
        }
        Err(e) => Err(format!("{}: {e}", env.display())),
    };
    match started {
        Ok(session) => worker.started(db, &session, key.id()).await,
        Err(error) => {
            ApiKey::revoke(db, key.id()).await?;
            let _ = fs::remove_file(&env);
            worker.fail(db, &error).await
        }
    }
}

/// The worktree phase. Blocking: git, file copies, and the repo's
/// `on_create`, which can take minutes.
fn prepare(root: &Path, branch: &str, base: Option<String>) -> Result<Prepared, Unprepared> {
    let nothing_made = |e: WorktreeError| Unprepared {
        error: e.to_string(),
        kept: false,
    };
    let checkout = Checkout::discover(root).map_err(nothing_made)?;
    let config = checkout.config().map_err(nothing_made)?;
    let options = CreateOptions {
        base,
        no_setup: false,
    };
    match worktree::create(&checkout, branch, &options) {
        Ok(created) => Ok(Prepared {
            path: created.path,
            agent: config.agent.name,
        }),
        // The checkout exists; only its setup failed.
        Err(WorktreeError::OnCreate { status, output, .. }) => Err(Unprepared {
            error: format!("on_create failed ({status})\n{output}"),
            kept: true,
        }),
        Err(e) => Err(nothing_made(e)),
    }
}

/// Where a worker's session reads its environment from.
fn env_file(state: &AppState, id: Uuid) -> PathBuf {
    state
        .place
        .data_dir
        .join("workers")
        .join(format!("{id}.env"))
}

/// The session's way back to the server. A file the session sources,
/// readable only by this account, so the key is never on a command line.
fn write_env(path: &Path, socket: &Path, token: &str, id: Uuid) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = format!(
        "export NIT_SOCKET={}\nexport NIT_API_KEY={}\nexport NIT_WORKER={}\n",
        quoted(&socket.to_string_lossy()),
        quoted(token),
        quoted(&id.to_string()),
    );
    fs::write(path, text)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

/// The `sh` line a session runs: the environment, then the agent, with
/// the prompt as its last argument.
fn session_line(env: &Path, command: &str, prompt: Option<&str>) -> String {
    let mut line = format!(". {} && {command}", quoted(&env.to_string_lossy()));
    if let Some(prompt) = prompt {
        line.push(' ');
        line.push_str(&quoted(prompt));
    }
    line
}

#[derive(Debug, thiserror::Error)]
pub enum RemoveError {
    #[error("`{0}` is still being set up: wait for it to start or fail")]
    Starting(String),
    #[error("could not end the session: {0}")]
    Session(String),
    #[error("{0}\nto remove it anyway, discarding what is in it: --force")]
    Worktree(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Take a worker down: its session, its worktree, its key, its row. The
/// branch is kept. A worktree with changes in it is refused unless
/// `force`, and then nothing has been removed but the session.
pub async fn remove(state: &AppState, worker: Worker, force: bool) -> Result<(), RemoveError> {
    if worker.state() == WorkerState::Starting {
        return Err(RemoveError::Starting(worker.branch().to_string()));
    }
    if let Some(session) = worker.session() {
        if worker.mux() == state.mux.name() {
            state
                .mux
                .kill(session)
                .await
                .map_err(|e| RemoveError::Session(e.to_string()))?;
        }
    }
    if worker.path().is_some() {
        let root = worker.repo_path().to_path_buf();
        let branch = worker.branch().to_string();
        let removed = spawn_blocking(move || {
            let checkout = Checkout::discover(&root)?;
            match worktree::remove(&checkout, &branch, force) {
                // Already removed by hand.
                Ok(_) | Err(WorktreeError::NotFound(_)) => Ok(()),
                Err(e) => Err(e),
            }
        })
        .await;
        match removed {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(RemoveError::Worktree(e.to_string())),
            Err(e) => return Err(RemoveError::Worktree(e.to_string())),
        }
    }
    if let Some(key) = worker.api_key_id() {
        ApiKey::revoke(&state.db, key).await?;
    }
    let _ = fs::remove_file(env_file(state, worker.id()));
    worker.delete(&state.db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_sources_its_environment_then_runs_the_agent_with_the_prompt() {
        let line = session_line(Path::new("/data/workers/w.env"), "claude", None);
        assert_eq!(line, ". '/data/workers/w.env' && claude");
        let line = session_line(
            Path::new("/data/w.env"),
            "claude --model x",
            Some("fix Ada's bug"),
        );
        assert_eq!(
            line,
            r". '/data/w.env' && claude --model x 'fix Ada'\''s bug'"
        );
    }
}
