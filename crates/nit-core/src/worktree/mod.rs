//! Worktrees under `<repo>/.nit/<branch>`: create, list, remove.
//!
//! A worktree is a second checkout of the same repository on its own
//! branch, so several lines of work (yours, or an agent's) sit side by side
//! without stashing. nit keeps them all in one ignored directory at the
//! repo's root.
//!
//! NOTE(canonical): this is the one place worktrees are made and set up.
//! Setup (copying files, `on_create`) happens only in [`create`].

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::git::{git_ok, GitError};
use crate::repo::{Repo, WORKTREES_DIR};

#[derive(Debug, thiserror::Error)]
pub enum WorktreeError {
    #[error("{0} is not inside a git repository")]
    NotARepo(PathBuf),
    #[error("{0} is a bare repository: nit needs a checkout to put worktrees beside")]
    Bare(PathBuf),
    #[error("'{0}' is not a valid branch name")]
    InvalidBranch(String),
    #[error("a worktree for '{branch}' already exists at {path}")]
    AlreadyExists { branch: String, path: PathBuf },
    #[error("'{branch}' is already checked out at {path}")]
    CheckedOutElsewhere { branch: String, path: PathBuf },
    #[error("no nit worktree for '{0}'")]
    NotFound(String),
    #[error("base '{0}' does not exist: pass --base, or set [worktree] base in nit.toml")]
    UnknownBase(String),
    #[error("{path}: {msg}")]
    Config { path: PathBuf, msg: String },
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// The worktree exists but its setup did not finish. It is left in
    /// place so the failure can be looked at; `nit worktree remove` clears it.
    #[error("on_create failed ({status}) in {path} — the worktree is kept; fix it there or remove it\n{output}")]
    OnCreate {
        path: PathBuf,
        status: String,
        output: String,
    },
    #[error(transparent)]
    Git(#[from] GitError),
}

/// A checkout of the repository: the main one, or a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    /// The branch checked out there; `None` when its HEAD is detached.
    pub branch: Option<String>,
    /// The commit it is on, abbreviated.
    pub head: String,
    /// Whether nit made it (it lives under `.nit/`). The main checkout and
    /// worktrees made by hand elsewhere are listed but never removed.
    pub managed: bool,
}

/// Where a new worktree's branch came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The branch already existed here.
    Local,
    /// It existed on the remote; the new local branch tracks it.
    Remote(String),
    /// A new branch, forked from this base.
    New(String),
}

#[derive(Debug, Clone, Default)]
pub struct CreateOptions {
    /// What a new branch forks from, over `nit.toml` and the default.
    /// Ignored when the branch already exists.
    pub base: Option<String>,
    /// Skip the copy and `on_create` steps.
    pub no_setup: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub path: PathBuf,
    pub branch: String,
    pub source: Source,
}

/// Create a worktree for `branch` and set it up.
///
/// The branch is, in order: the local branch of that name; the remote's
/// (`origin/<branch>`, tracked by a new local branch); or a new branch
/// forked from the base — `options.base`, else `nit.toml`'s
/// `[worktree] base`, else the remote's default branch, else `HEAD`.
pub fn create(
    repo: &Repo,
    branch: &str,
    options: &CreateOptions,
) -> Result<Created, WorktreeError> {
    if !git_ok(repo.root(), &["check-ref-format", "--branch", branch]) {
        return Err(WorktreeError::InvalidBranch(branch.to_string()));
    }
    let path = repo.worktrees_dir().join(branch);
    if let Some(existing) = list(repo)?
        .into_iter()
        .find(|w| w.branch.as_deref() == Some(branch))
    {
        return Err(if existing.managed {
            WorktreeError::AlreadyExists {
                branch: branch.to_string(),
                path: existing.path,
            }
        } else {
            WorktreeError::CheckedOutElsewhere {
                branch: branch.to_string(),
                path: existing.path,
            }
        });
    }
    if path.exists() {
        return Err(WorktreeError::AlreadyExists {
            branch: branch.to_string(),
            path,
        });
    }

    let config = repo.config()?;
    ignore_worktrees_dir(repo)?;
    let target = path.to_string_lossy().to_string();

    let source = if ref_exists(repo, &format!("refs/heads/{branch}")) {
        repo.git(&["worktree", "add", &target, branch])?;
        Source::Local
    } else if ref_exists(repo, &format!("refs/remotes/origin/{branch}")) {
        let remote = format!("origin/{branch}");
        repo.git(&["worktree", "add", "--track", "-b", branch, &target, &remote])?;
        Source::Remote(remote)
    } else {
        let base = options
            .base
            .clone()
            .or_else(|| config.worktree.base.clone())
            .unwrap_or_else(|| default_base(repo));
        if !git_ok(
            repo.root(),
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{base}^{{commit}}"),
            ],
        ) {
            return Err(WorktreeError::UnknownBase(base));
        }
        // `--no-track`: a new branch forked from `origin/main` is not a
        // branch *of* `origin/main`; pushing it should not target main.
        repo.git(&[
            "worktree",
            "add",
            "--no-track",
            "-b",
            branch,
            &target,
            &base,
        ])?;
        Source::New(base)
    };

    if !options.no_setup {
        copy_files(repo, &path, &config.worktree.copy)?;
        if let Some(command) = &config.worktree.on_create {
            on_create(&path, command)?;
        }
    }

    Ok(Created {
        path,
        branch: branch.to_string(),
        source,
    })
}

/// Every checkout of the repository, the main one first.
pub fn list(repo: &Repo) -> Result<Vec<Worktree>, WorktreeError> {
    let managed_root = repo.worktrees_dir();
    let out = repo.git(&["worktree", "list", "--porcelain"])?;
    let mut worktrees = Vec::new();
    for block in out.split("\n\n") {
        let mut path = None;
        let mut head = String::new();
        let mut branch = None;
        for line in block.lines() {
            if let Some(p) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(p));
            } else if let Some(h) = line.strip_prefix("HEAD ") {
                head = h.chars().take(8).collect();
            } else if let Some(b) = line.strip_prefix("branch ") {
                branch = Some(b.strip_prefix("refs/heads/").unwrap_or(b).to_string());
            }
        }
        if let Some(path) = path {
            let managed = path.starts_with(&managed_root);
            worktrees.push(Worktree {
                path,
                branch,
                head,
                managed,
            });
        }
    }
    Ok(worktrees)
}

/// The nit worktree for `branch`.
pub fn find(repo: &Repo, branch: &str) -> Result<Worktree, WorktreeError> {
    list(repo)?
        .into_iter()
        .find(|w| w.managed && w.branch.as_deref() == Some(branch))
        .ok_or_else(|| WorktreeError::NotFound(branch.to_string()))
}

/// Remove `branch`'s worktree. The branch itself is kept. git refuses a
/// worktree with uncommitted or untracked changes unless `force`.
pub fn remove(repo: &Repo, branch: &str, force: bool) -> Result<Worktree, WorktreeError> {
    let worktree = find(repo, branch)?;
    let target = worktree.path.to_string_lossy().to_string();
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(&target);
    repo.git(&args)?;
    // `feature/x` leaves an empty `.nit/feature` behind.
    let mut dir = worktree.path.parent();
    let stop = repo.worktrees_dir();
    while let Some(d) = dir {
        if d == stop || !d.starts_with(&stop) || fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
    Ok(worktree)
}

fn ref_exists(repo: &Repo, name: &str) -> bool {
    git_ok(repo.root(), &["show-ref", "--verify", "--quiet", name])
}

/// The remote's default branch (`origin/main`, say) when the clone knows
/// it, else `HEAD`.
fn default_base(repo: &Repo) -> String {
    repo.git(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "HEAD".to_string())
}

/// Keep `.nit/` out of `git status` without touching the repo's tracked
/// `.gitignore`: `.git/info/exclude` is local to this clone.
fn ignore_worktrees_dir(repo: &Repo) -> Result<(), WorktreeError> {
    let exclude = repo.root().join(".git").join("info").join("exclude");
    let line = format!("/{WORKTREES_DIR}/");
    let current = match fs::read_to_string(&exclude) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(WorktreeError::Io {
                path: exclude,
                source,
            })
        }
    };
    if current.lines().any(|l| l.trim() == line) {
        return Ok(());
    }
    let io = |source| WorktreeError::Io {
        path: exclude.clone(),
        source,
    };
    if let Some(parent) = exclude.parent() {
        fs::create_dir_all(parent).map_err(io)?;
    }
    let mut next = current;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(&line);
    next.push('\n');
    fs::write(&exclude, next).map_err(io)
}

/// Copy the configured untracked files from the main checkout. A path that
/// isn't there is skipped: `.env` is optional in most repos.
fn copy_files(repo: &Repo, worktree: &Path, paths: &[String]) -> Result<(), WorktreeError> {
    for relative in paths {
        let from = repo.root().join(relative);
        if !from.is_file() {
            continue;
        }
        let to = worktree.join(relative);
        let io = |source| WorktreeError::Io {
            path: to.clone(),
            source,
        };
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        fs::copy(&from, &to).map_err(io)?;
    }
    Ok(())
}

/// Run the repo's `on_create` command in the new worktree.
fn on_create(worktree: &Path, command: &str) -> Result<(), WorktreeError> {
    let output = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(worktree)
        .output()
        .map_err(|source| WorktreeError::Io {
            path: worktree.to_path_buf(),
            source,
        })?;
    if output.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Err(WorktreeError::OnCreate {
        path: worktree.to_path_buf(),
        status: output.status.to_string(),
        output: text.trim().to_string(),
    })
}

#[cfg(test)]
mod tests;
