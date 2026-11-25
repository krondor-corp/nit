//! [`SessionFiles`] — what a worker's session is started with: where to
//! report, which worker it is, and the system prompt for its agent.
//!
//! Both are files under the data directory, read by the session as it
//! starts, so nothing of them is on a command line.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use nit_core::config::WORKER_ENV;
use nit_core::config::{Provider, Session};
use nit_core::paths::SOCKET_ENV;
use nit_core::sh;

use super::worktree::Worktree;
use crate::state::AppState;
use nit_core::config::{Facts, SystemPrompt};

pub(super) struct SessionFiles {
    /// Sourced by the session: the daemon's socket and the worker's id.
    env: PathBuf,
    /// The system prompt, filled in for this worker.
    system_prompt: PathBuf,
}

impl SessionFiles {
    /// The files of `worktree`'s session, whether or not they exist.
    pub(super) fn of(worktree: &Worktree, state: &AppState) -> Self {
        let dir = state.paths.workers_dir();
        let id = worktree.id();
        Self {
            env: dir.join(format!("{id}.env")),
            system_prompt: dir.join(format!("{id}.prompt.md")),
        }
    }

    /// Write both, for a session that will run in `cwd`.
    pub(super) fn write(
        &self,
        worktree: &Worktree,
        cwd: &Path,
        state: &AppState,
    ) -> Result<(), String> {
        let prompt = SystemPrompt::load(&state.paths.prompt_file())
            .map_err(|e| e.to_string())?
            .render(&Facts {
                repo: worktree.repo(),
                branch: worktree.branch(),
                worktree: cwd,
                issue: worktree.issue(),
            });
        let env = format!(
            "export {SOCKET_ENV}={}\nexport {WORKER_ENV}={}\n",
            sh::quote(&state.paths.socket().to_string_lossy()),
            sh::quote(&worktree.id().to_string()),
        );
        Self::put(&self.system_prompt, &prompt)
            .and_then(|()| Self::put(&self.env, &env))
            .map_err(|(path, e)| format!("{}: {e}", path.display()))
    }

    /// Write a file only this user can read.
    fn put<'a>(path: &'a Path, text: &str) -> Result<(), (&'a Path, io::Error)> {
        let write = || {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, text)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        };
        write().map_err(|e| (path, e))
    }

    /// The `sh` line the session runs: its environment, then the agent
    /// (`agent` is the line that starts it) in `session`, with the system
    /// prompt and nit's MCP server, and `prompt` as its last argument.
    pub(super) fn line(
        &self,
        agent: &str,
        provider: Provider,
        session: &Session,
        prompt: Option<&str>,
    ) -> String {
        let mut line = format!(
            ". {} && {agent} {} {} {}",
            sh::quote(&self.env.to_string_lossy()),
            provider.session_words(session),
            provider.system_prompt_words(&self.system_prompt),
            provider.mcp_words(),
        );
        if let Some(prompt) = prompt {
            line.push(' ');
            line.push_str(&provider.prompt_words(prompt));
        }
        line
    }

    pub(super) fn remove(&self) {
        let _ = fs::remove_file(&self.env);
        let _ = fs::remove_file(&self.system_prompt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_sources_its_environment_then_runs_the_agent_with_the_prompt() {
        let files = SessionFiles {
            env: PathBuf::from("/data/workers/w.env"),
            system_prompt: PathBuf::from("/data/workers/w.prompt.md"),
        };
        let line = files.line(
            "'claude' '--model' 'x'",
            Provider::ClaudeCode,
            &Session::New("s1".into()),
            Some("fix Ada's bug"),
        );
        assert_eq!(
            line,
            format!(
                ". '/data/workers/w.env' && 'claude' '--model' 'x' --session-id 's1' \
                 --append-system-prompt \"$(cat '/data/workers/w.prompt.md')\" {} \
                 -- 'fix Ada'\\''s bug'",
                Provider::ClaudeCode.mcp_words()
            )
        );
        let bare = files.line(
            "'claude'",
            Provider::ClaudeCode,
            &Session::Resume("s1".into()),
            None,
        );
        assert!(bare.contains("--resume 's1'"), "{bare}");
        assert!(bare.ends_with(&Provider::ClaudeCode.mcp_words()), "{bare}");
    }
}
