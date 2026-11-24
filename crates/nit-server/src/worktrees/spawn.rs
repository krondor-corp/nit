//! Setting a worktree up, and taking it down.
//!
//! Setup has phases — the worktree, then, if an agent was asked for, its
//! session — and each can fail. A failure is recorded on the worktree
//! with what was said, and whatever had been made is kept so it can be
//! looked at.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tokio::task::spawn_blocking;
use uuid::Uuid;

use nit_api::worktrees::{Phase, WorktreeState};
use nit_core::agents::sh_quote as quoted;
use nit_core::repo::WORKTREES_DIR;
use nit_core::worktree::{self as checkout, CreateOptions};
use nit_core::{Agents, AgentsError, Provider, Repo as Checkout, WorktreeError as CheckoutError};

use super::Worktree;
use crate::auth::ApiKey;
use crate::mux::Launch;
use crate::state::AppState;
use crate::system_prompt::{self, Facts};

/// An agent chosen for a worker: its name, and the line that starts it.
struct Chosen {
    name: String,
    line: String,
    provider: Provider,
}

/// The agent a worker runs. The nearest name that is set wins: the
/// spawn's, the repo's `nit.toml`, then the machine's default. Its
/// harness is run, to see that it is there and new enough.
fn choose(agents: &Path, repo: &Path, spawn: Option<&str>) -> Result<Chosen, String> {
    let agents = Agents::load_from(agents).map_err(|e| e.to_string())?;
    let config = Checkout::discover(repo)
        .and_then(|checkout| checkout.config())
        .map_err(|e| e.to_string())?;
    let name = spawn
        .or(config.agent.name.as_deref())
        .unwrap_or(agents.default_name());
    let agent = agents.get(name).map_err(|e| e.to_string())?;
    agents
        .harness_of(agent)
        .check()
        .map_err(|e| format!("agent `{name}`: {e}"))?;
    Ok(Chosen {
        name: name.to_string(),
        line: agents.line(agent),
        provider: agents.harness_of(agent).provider(),
    })
}

/// The agents on this machine, as the file says now: an edit needs no
/// restart.
pub async fn load_agents(state: &AppState) -> Result<Agents, AgentsError> {
    let path = state.place.config_file.clone();
    spawn_blocking(move || Agents::load_from(&path))
        .await
        .unwrap_or_else(|e| {
            Err(AgentsError::Invalid {
                path: state.place.config_file.clone(),
                msg: e.to_string(),
            })
        })
}

/// A failed worktree phase: what to say, and whether a worktree was made
/// anyway.
struct Unprepared {
    error: String,
    kept: bool,
}

/// What a worktree is being set up for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// The worktree, and nothing in it.
    Worktree,
    /// An agent's session in it.
    Agent,
}

/// Set `worker` up from the phase it is at: make its worktree if that is
/// still to do, then start its agent if one is wanted. Never fails as a
/// function: the outcome is the row.
pub async fn run(state: AppState, mut worker: Worktree, want: Want) {
    if let Err(e) = set_up(&state, &mut worker, want).await {
        tracing::error!("could not record the state of {}: {e}", worker.label());
    }
}

async fn set_up(state: &AppState, worker: &mut Worktree, want: Want) -> Result<(), sqlx::Error> {
    if worker.phase() == Some(Phase::Worktree) && !make(state, worker).await? {
        return Ok(());
    }
    match want {
        Want::Worktree => worker.ready(&state.db).await,
        Want::Agent => start_agent(state, worker).await,
    }
}

/// The worktree phase. Whether it was made; if not, the failure is
/// recorded.
async fn make(state: &AppState, worker: &mut Worktree) -> Result<bool, sqlx::Error> {
    let db = &state.db;

    let root = worker.repo_path().to_path_buf();
    let branch = worker.branch().to_string();
    let base = worker.base().map(str::to_string);
    // Claimed before it is made: if the server stops mid-setup, the
    // half-made worktree is still this worker's to remove.
    let path = root.join(WORKTREES_DIR).join(&branch);
    worker.claim_worktree(db, Some(&path)).await?;
    let prepared = spawn_blocking(move || prepare(&root, &branch, base)).await;
    match prepared {
        Ok(Ok(made)) => {
            worker.claim_worktree(db, Some(&made)).await?;
            Ok(true)
        }
        Ok(Err(unprepared)) => {
            if !unprepared.kept {
                // Nothing was made: whatever is at that path is not ours.
                worker.claim_worktree(db, None).await?;
            }
            worker.fail(db, &unprepared.error).await?;
            Ok(false)
        }
        Err(e) => {
            worker.fail(db, &format!("setup stopped: {e}")).await?;
            Ok(false)
        }
    }
}

/// The session phase: choose the agent, give its session a way to call
/// back, and start it in the worktree.
async fn start_agent(state: &AppState, worker: &mut Worktree) -> Result<(), sqlx::Error> {
    let db = &state.db;
    worker.enter(db, Phase::Session).await?;
    let Some(cwd) = worker.path().map(Path::to_path_buf) else {
        return worker.fail(db, "there is no worktree to start it in").await;
    };
    let agents = state.place.config_file.clone();
    let root = worker.repo_path().to_path_buf();
    let named = worker.agent().map(str::to_string);
    let chosen = spawn_blocking(move || choose(&agents, &root, named.as_deref()))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    let chosen = match chosen {
        Ok(chosen) => chosen,
        Err(error) => return worker.fail(db, &error).await,
    };
    worker.choose_agent(db, &chosen.name).await?;
    // What the agent is told first, for this worker, in a file its
    // session reads as it starts.
    let prompt_file = system_prompt_file(state, worker.id());
    let written = system_prompt::load(&state.place.system_prompt_file)
        .map(|template| {
            system_prompt::render(
                &template,
                &Facts {
                    repo: worker.repo(),
                    branch: worker.branch(),
                    worktree: &cwd.to_string_lossy(),
                    issue: worker.issue(),
                },
            )
        })
        .map_err(|e| e.to_string())
        .and_then(|text| {
            prompt_file
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&prompt_file, text))
                .map_err(|e| format!("{}: {e}", prompt_file.display()))
        });
    if let Err(error) = written {
        return worker.fail(db, &error).await;
    }
    let command = format!(
        "{} {}",
        chosen.line,
        chosen.provider.system_prompt_words(&prompt_file)
    );
    // A session that ran here before had a key of its own.
    if let Some(old) = worker.api_key_id() {
        ApiKey::revoke(db, old).await?;
    }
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
                    cwd: &cwd,
                    command: &line,
                })
                .await
                .map_err(|e| e.to_string())
        }
        Err(e) => Err(format!("{}: {e}", env.display())),
    };
    match started {
        Ok(session) => {
            worker
                .started(db, state.mux.name(), &session, key.id())
                .await
        }
        Err(error) => {
            ApiKey::revoke(db, key.id()).await?;
            let _ = fs::remove_file(&env);
            worker.fail(db, &error).await
        }
    }
}

/// The worktree phase. Blocking: git, file copies, and the repo's
/// `on_create`, which can take minutes.
fn prepare(root: &Path, branch: &str, base: Option<String>) -> Result<PathBuf, Unprepared> {
    let nothing_made = |e: CheckoutError| Unprepared {
        error: e.to_string(),
        kept: false,
    };
    let checkout = Checkout::discover(root).map_err(nothing_made)?;
    let options = CreateOptions {
        base,
        no_setup: false,
    };
    match checkout::create(&checkout, branch, &options) {
        Ok(created) => Ok(created.path),
        // The checkout exists; only its setup failed.
        Err(CheckoutError::OnCreate { status, output, .. }) => Err(Unprepared {
            error: format!("on_create failed ({status})\n{output}"),
            kept: true,
        }),
        Err(e) => Err(nothing_made(e)),
    }
}

/// Where a worker's system prompt is written for its session to read.
fn system_prompt_file(state: &AppState, id: Uuid) -> PathBuf {
    state
        .place
        .data_dir
        .join("workers")
        .join(format!("{id}.prompt.md"))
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

/// Take a worktree down: its agent's session and key if it has them, the
/// worktree, its row. The
/// branch is kept. A worktree with changes in it is refused unless
/// `force`, and then nothing has been removed but the session.
pub async fn remove(state: &AppState, worker: Worktree, force: bool) -> Result<(), RemoveError> {
    if worker.state() == WorktreeState::Starting {
        return Err(RemoveError::Starting(worker.branch().to_string()));
    }
    if let Some(session) = worker.session() {
        if worker.mux() == Some(state.mux.name()) {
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
            match checkout::remove(&checkout, &branch, force) {
                // Already removed by hand.
                Ok(_) | Err(CheckoutError::NotFound(_)) => Ok(()),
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
    let _ = fs::remove_file(system_prompt_file(state, worker.id()));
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
