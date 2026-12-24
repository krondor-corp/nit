//! [`SessionFiles`] — what a worker's session is started with: where to
//! report, which worker it is, its harness's API key if it runs by one,
//! and the system prompt for its agent.
//!
//! Both are files under the data directory, read by the session as it
//! starts, so nothing of them is on a command line.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use nit_core::config::WORKER_ENV;
use nit_core::config::{Harness, Home, Provider, Session};
use nit_core::paths::SOCKET_ENV;
use nit_core::sh;

use super::worktree::Worktree;
use crate::state::AppState;
use nit_core::config::{Facts, HomeFacts, SystemPrompt};

pub(super) struct SessionFiles {
    /// Sourced by the session: the daemon's socket, the worker's id, and
    /// its harness's API key.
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

    /// Write both, for a session of `harness` that will run in `cwd`: for
    /// a worker in a home, with its profile's `home` as the config has it
    /// now. The key is read now: a new one in its file is the next
    /// start's.
    pub(super) fn write(
        &self,
        worktree: &Worktree,
        harness: &Harness,
        cwd: &Path,
        home: Option<&Home>,
        state: &AppState,
    ) -> Result<(), String> {
        let prompt = match (worktree.home_of(), home) {
            (Some(profile), Some(home)) => {
                let instructions = match home.prompt_file() {
                    Some(file) => Some(
                        fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?,
                    ),
                    None => None,
                };
                let facts = HomeFacts {
                    profile,
                    home: cwd,
                    dirs: home.dirs(),
                    instructions: instructions.as_deref(),
                };
                match worktree.standing_for() {
                    Some(_) => SystemPrompt::standing(&facts),
                    None => SystemPrompt::housed(&facts, worktree.branch(), worktree.issue()),
                }
            }
            (Some(profile), None) => {
                return Err(format!(
                    "the profile `{profile}` has no `home` in the config any more: a worker there \
                     has nowhere to sit"
                ))
            }
            (None, _) => SystemPrompt::load(&state.paths.prompt_file())
                .map_err(|e| e.to_string())?
                .render(&Facts {
                    repo: worktree.repo(),
                    branch: worktree.branch(),
                    worktree: cwd,
                    issue: worktree.issue(),
                }),
        };
        let mut env = format!(
            "export {SOCKET_ENV}={}\nexport {WORKER_ENV}={}\n",
            sh::quote(&state.paths.socket().to_string_lossy()),
            sh::quote(&worktree.id().to_string()),
        );
        if let Some((variable, key)) = harness.key().map_err(|e| e.to_string())? {
            env.push_str(&format!("export {variable}={}\n", sh::quote(&key)));
        }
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
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(path)?;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
            file.write_all(text.as_bytes())
        };
        write().map_err(|e| (path, e))
    }

    /// The system prompt the session was started with.
    pub(super) fn system_prompt(&self) -> io::Result<String> {
        fs::read_to_string(&self.system_prompt)
    }

    /// The `sh` line the session runs in `cwd`: its environment, then the
    /// agent (`agent` is the line that starts it) in `session`, with
    /// whatever of the system prompt, nit's MCP server, working
    /// unattended and the other directories it may use (`dirs`) its
    /// harness has words for, and `prompt` as its last argument.
    pub(super) fn line(
        &self,
        agent: &str,
        provider: Provider,
        session: &Session,
        cwd: &Path,
        dirs: &[PathBuf],
        prompt: Option<&str>,
    ) -> String {
        let words = [
            provider.session_words(session),
            provider.system_prompt_words(&self.system_prompt),
            provider.mcp_words(),
            provider.worker_words(cwd),
            provider.dirs_words(dirs),
            prompt.map(|prompt| provider.prompt_words(prompt)),
        ];
        let mut line = format!(". {} && {agent}", sh::quote(&self.env.to_string_lossy()));
        for word in words.into_iter().flatten() {
            line.push(' ');
            line.push_str(&word);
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
            Path::new("/repo/.nit/a"),
            &[],
            Some("fix Ada's bug"),
        );
        assert_eq!(
            line,
            format!(
                ". '/data/workers/w.env' && 'claude' '--model' 'x' --session-id 's1' \
                 --append-system-prompt \"$(cat '/data/workers/w.prompt.md')\" {} \
                 -- 'fix Ada'\\''s bug'",
                Provider::ClaudeCode.mcp_words().unwrap()
            )
        );
        let bare = files.line(
            "'claude'",
            Provider::ClaudeCode,
            &Session::Resume("s1".into()),
            Path::new("/repo/.nit/a"),
            &[PathBuf::from("/home/ada/Drop box")],
            None,
        );
        assert!(bare.contains("--resume 's1'"), "{bare}");
        assert!(bare.ends_with("--add-dir '/home/ada/Drop box'"), "{bare}");
    }

    #[test]
    fn an_antigravity_session_is_told_its_prompt_by_its_hook_and_named_only_to_resume() {
        let files = SessionFiles {
            env: PathBuf::from("/data/workers/w.env"),
            system_prompt: PathBuf::from("/data/workers/w.prompt.md"),
        };
        let cwd = Path::new("/repo/.nit/a");
        let unattended = Provider::Antigravity.worker_words(cwd).unwrap();
        let new = files.line(
            "'agy' '--model' 'gemini-4-hydrogen-high'",
            Provider::Antigravity,
            &Session::New("s1".into()),
            cwd,
            &[],
            Some("fix it"),
        );
        assert_eq!(
            new,
            format!(
                ". '/data/workers/w.env' && 'agy' '--model' 'gemini-4-hydrogen-high' \
                 {unattended} -i 'fix it'"
            )
        );
        let resumed = files.line(
            "'agy'",
            Provider::Antigravity,
            &Session::Resume("c1".into()),
            cwd,
            &[],
            None,
        );
        assert_eq!(
            resumed,
            format!(". '/data/workers/w.env' && 'agy' --conversation 'c1' {unattended}")
        );
    }
}
