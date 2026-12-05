//! Running `git`, and reading what it says.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("could not run git: {0}")]
    Spawn(io::Error),
    /// git ran and said no. `stderr` is its own words.
    #[error("git {args}: {stderr}")]
    Failed { args: String, stderr: String },
}

/// Run `git <args>` in `dir`; its stdout, trimmed.
pub fn git(dir: &Path, args: &[&str]) -> Result<String, GitError> {
    git_with(dir, &[], args)
}

/// Run `git <args>` in `dir`; its stdout exactly as written. For what is
/// read by line (a file's text, a diff): trimming it would drop blank
/// lines at its start and end, and so move every line after them.
pub fn git_raw(dir: &Path, args: &[&str]) -> Result<String, GitError> {
    run(dir, &[], args)
}

/// [`git`], with `env` set for it: another index file, say.
pub fn git_with(dir: &Path, env: &[(&str, &OsStr)], args: &[&str]) -> Result<String, GitError> {
    Ok(run(dir, env, args)?.trim().to_string())
}

fn run(dir: &Path, env: &[(&str, &OsStr)], args: &[&str]) -> Result<String, GitError> {
    let output = Command::new("git")
        .current_dir(dir)
        .envs(env.iter().copied())
        .args(args)
        .output()
        .map_err(GitError::Spawn)?;
    if !output.status.success() {
        return Err(GitError::Failed {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Whether `git <args>` succeeds in `dir` — for questions git answers with
/// its exit status (`show-ref --verify`, `check-ref-format`).
pub fn git_ok(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .is_ok_and(|o| o.status.success())
}
