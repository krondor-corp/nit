//! `nit worktree …` (`nit wt …`) — the worktrees nit tracks. Each is a
//! call to the daemon; one with an agent in it is a worker (`nit spawn`,
//! `nit worker`).
//!
//! `--repo` names a registered repo. Without it the repo is the one the
//! current directory is in.

pub mod attach;
pub mod create;
pub mod ls;
pub mod path;
pub mod rm;

use std::{env, fmt, io};

use clap::Args;
use nit_api::worktrees::{Activity, Phase, WorktreeInfo, WorktreeLsOutput, WorktreeState};

use crate::cli::client::ClientError;
use crate::cli::op::{LogSink, Op, Render};
use crate::context::{AppCtx, ContextError};

/// The worktrees nit tracks: make, attach, list, remove
#[derive(Args, Debug, Clone)]
pub struct Worktree {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// Make a worktree for a branch (new, existing, or on the remote)
    #[command(visible_alias = "new")]
    (Create, create::Create),
    /// Track a worktree made outside nit, where it is, with no agent in it
    (Attach, attach::Attach),
    /// List the worktrees nit tracks, in every repo
    #[command(visible_alias = "list")]
    (Ls, ls::Ls),
    /// Print a worktree's path: cd "$(nit wt path <branch>)"
    (Path, path::Path),
    /// Remove a worktree, and its agent if it has one (the branch is kept)
    #[command(visible_alias = "remove")]
    (Rm, rm::Rm),
}

impl Op for Worktree {
    type Context = AppCtx;
    type Error = OpError;
    type Output = OpOutput;

    fn build_context(&self, app: AppCtx) -> Result<AppCtx, OpError> {
        Ok(app)
    }

    fn run(&self, app: AppCtx) -> Result<OpOutput, OpError> {
        self.command.run(app)
    }

    fn log_sink(&self) -> LogSink {
        self.command.log_sink()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum WorktreeError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("could not read the current directory: {0}")]
    Cwd(io::Error),
    #[error("nit tracks no worktree for `{0}` here: see `nit wt ls`")]
    NotFound(String),
    #[error("the worktree for `{branch}` could not be set up\n{error}")]
    Failed { branch: String, error: String },
}

/// Which repo a command is about.
#[derive(Args, Debug, Clone)]
pub struct Where {
    /// A registered repo (default: the one this directory is in)
    #[arg(long)]
    pub repo: Option<String>,
}

impl Where {
    /// The repo's name, or failing that the directory to find it from:
    /// what the worktree procedures take as `repo` and `path`.
    fn named(&self) -> Result<(Option<String>, Option<String>), WorktreeError> {
        if self.repo.is_some() {
            return Ok((self.repo.clone(), None));
        }
        let cwd = env::current_dir().map_err(WorktreeError::Cwd)?;
        Ok((None, Some(cwd.to_string_lossy().to_string())))
    }
}

/// A worktree's state in a few words: `starting (worktree)`, `ready`,
/// `running, waiting on you`, `failed (session)`.
pub fn describe(worktree: &WorktreeInfo) -> String {
    let phase = match worktree.phase {
        Some(Phase::Worktree) => " (worktree)",
        Some(Phase::Session) => " (session)",
        None => "",
    };
    match worktree.state {
        WorktreeState::Starting => format!("starting{phase}"),
        WorktreeState::Failed => format!("failed{phase}"),
        WorktreeState::Ready => "ready".to_string(),
        WorktreeState::Exited => "exited".to_string(),
        WorktreeState::Running => match worktree.activity {
            Some(Activity::Working) => "running, working".to_string(),
            Some(Activity::Idle) => "running, idle".to_string(),
            Some(Activity::Waiting) => "running, waiting on you".to_string(),
            None => "running".to_string(),
        },
    }
}

impl Render for WorktreeLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.worktrees.is_empty() {
            return write!(
                f,
                "none: `nit wt create <branch>` makes a worktree, \
                 `nit spawn <repo> <branch>` starts an agent in one"
            );
        }
        let names: Vec<String> = self
            .worktrees
            .iter()
            .map(|w| format!("{} {}", w.repo, w.branch))
            .collect();
        let states: Vec<String> = self.worktrees.iter().map(describe).collect();
        let name_width = names.iter().map(String::len).max().unwrap_or(0);
        let state_width = states.iter().map(String::len).max().unwrap_or(0);
        for (i, worktree) in self.worktrees.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{:<name_width$}  {:<state_width$}", names[i], states[i])?;
            if let Some(issue) = &worktree.issue {
                write!(f, "  {issue}")?;
            }
            if let Some(agent) = &worktree.agent {
                write!(f, "  {agent}")?;
            }
            if let (Some(mux), Some(session)) = (&worktree.mux, &worktree.session) {
                write!(f, "  {mux} {session}")?;
            }
            // The first line says what went wrong; `--json` has it all.
            if let Some(line) = worktree.error.as_deref().and_then(|e| e.lines().next()) {
                write!(f, "\n    {line}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use nit_api::workers::PrMode;

    use super::*;

    fn worktree(
        state: WorktreeState,
        phase: Option<Phase>,
        activity: Option<Activity>,
    ) -> WorktreeInfo {
        WorktreeInfo {
            id: String::new(),
            repo: "app".to_string(),
            branch: "a".to_string(),
            home_of: None,
            base: None,
            parent: None,
            issue: None,
            picked_up: false,
            agent: None,
            harness: None,
            harness_session: None,
            state,
            phase,
            activity,
            error: None,
            path: None,
            mux: None,
            session: None,
            pr_mode: PrMode::Ready,
            pr: None,
            last_commit: None,
            step: None,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn a_state_reads_as_what_a_person_would_ask() {
        use Activity::*;
        use WorktreeState::*;
        for (state, phase, activity, said) in [
            (Starting, Some(Phase::Worktree), None, "starting (worktree)"),
            (Ready, None, None, "ready"),
            (Running, None, None, "running"),
            (Running, None, Some(Waiting), "running, waiting on you"),
            (Running, None, Some(Idle), "running, idle"),
            (Failed, Some(Phase::Session), None, "failed (session)"),
            (Exited, None, Some(Working), "exited"),
        ] {
            assert_eq!(describe(&worktree(state, phase, activity)), said);
        }
    }
}
