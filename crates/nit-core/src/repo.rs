//! Finding the repository a directory belongs to.

use std::path::{Path, PathBuf};

use crate::config::RepoConfig;
use crate::git::{git, GitError};
use crate::worktree::WorktreeError;

/// Where nit keeps a repo's worktrees, relative to its root.
pub const WORKTREES_DIR: &str = ".nit";

/// A git repository on this machine: its main checkout, whichever of its
/// worktrees you happen to be standing in.
#[derive(Debug, Clone)]
pub struct Repo {
    root: PathBuf,
}

impl Repo {
    /// The repository `dir` is inside. From one of its worktrees this is
    /// still the main checkout, so `nit worktree` behaves the same anywhere
    /// in the repo.
    pub fn discover(dir: &Path) -> Result<Self, WorktreeError> {
        let common = git(
            dir,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .map_err(|e| match e {
            GitError::Failed { .. } => WorktreeError::NotARepo(dir.to_path_buf()),
            e => WorktreeError::Git(e),
        })?;
        // `<root>/.git` for a normal checkout. A bare repository has no
        // checkout to put `.nit/` beside.
        let common = PathBuf::from(common);
        match common.file_name() {
            Some(name) if name == ".git" => {}
            _ => return Err(WorktreeError::Bare(common)),
        }
        let root = common
            .parent()
            .ok_or_else(|| WorktreeError::Bare(common.clone()))?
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
    pub fn config(&self) -> Result<RepoConfig, WorktreeError> {
        RepoConfig::load(&self.root)
    }

    pub(crate) fn git(&self, args: &[&str]) -> Result<String, GitError> {
        git(&self.root, args)
    }
}
