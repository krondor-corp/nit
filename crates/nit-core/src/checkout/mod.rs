//! [`Checkout`] — a git repository on this machine, as its main checkout:
//! finding it, its `nit.toml`, and the worktrees nit keeps in it.

mod config;
mod snapshot;
mod worktree;

pub use config::{AgentConfig, CheckoutConfig, WorktreeConfig, CONFIG_FILE};
pub use snapshot::{Snapshot, SnapshotError};
pub use worktree::{CheckoutError, CreateOptions, Created, GitWorktree, Source};

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::git::{git, GitError};

/// Where nit keeps a repo's worktrees, relative to its root.
pub const WORKTREES_DIR: &str = ".nit";

/// A git repository on this machine: its main checkout, whichever of its
/// worktrees you happen to be standing in.
#[derive(Debug, Clone)]
pub struct Checkout {
    root: PathBuf,
}

impl Checkout {
    /// The repository `dir` is inside. From one of its worktrees this is
    /// still the main checkout, so `nit worktree` behaves the same anywhere
    /// in the repo.
    pub fn discover(dir: &Path) -> Result<Self, CheckoutError> {
        let common = git(
            dir,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .map_err(|e| match e {
            GitError::Failed { .. } => CheckoutError::NotARepo(dir.to_path_buf()),
            e => CheckoutError::Git(e),
        })?;
        // `<root>/.git` for a normal checkout. A bare repository has no
        // checkout to put `.nit/` beside.
        let common = PathBuf::from(common);
        match common.file_name() {
            Some(name) if name == ".git" => {}
            _ => return Err(CheckoutError::Bare(common)),
        }
        let root = common
            .parent()
            .ok_or_else(|| CheckoutError::Bare(common.clone()))?
            .to_path_buf();
        Ok(Self { root })
    }

    /// The main checkout's directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where this repo's nit worktrees live: `<root>/.nit`.
    pub fn worktrees_dir(&self) -> PathBuf {
        self.root.join(WORKTREES_DIR)
    }

    /// The repo's `nit.toml`, or the defaults when it has none.
    pub fn config(&self) -> Result<CheckoutConfig, CheckoutError> {
        CheckoutConfig::load(&self.root)
    }

    /// Keep `pattern` out of `git status` in every checkout of this repo,
    /// without touching its tracked `.gitignore`: `.git/info/exclude` is
    /// local to this clone. Adding a pattern twice is harmless.
    pub fn exclude(&self, pattern: &str) -> Result<(), CheckoutError> {
        let exclude = self.root.join(".git").join("info").join("exclude");
        let current = match fs::read_to_string(&exclude) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(error) => {
                return Err(CheckoutError::Io {
                    path: exclude,
                    error,
                })
            }
        };
        if current.lines().any(|l| l.trim() == pattern) {
            return Ok(());
        }
        let io = |error| CheckoutError::Io {
            path: exclude.clone(),
            error,
        };
        if let Some(parent) = exclude.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let mut next = current;
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(pattern);
        next.push('\n');
        fs::write(&exclude, next).map_err(io)
    }

    pub(crate) fn git(&self, args: &[&str]) -> Result<String, GitError> {
        git(&self.root, args)
    }
}

#[cfg(test)]
mod tests;
