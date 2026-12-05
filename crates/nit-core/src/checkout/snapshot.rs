//! [`Snapshot`] — a worktree exactly as it was at one moment, committed
//! or not, as a git commit made off to the side.
//!
//! A diff you read while an agent keeps editing has to be of something
//! fixed, and so does a comment on its lines: that is a snapshot. It is
//! made the way `git stash create` makes one, with an index of its own,
//! so the branch, the worktree's index and its files are left alone. It
//! is kept from git's garbage collection by a ref under
//! `refs/nit/snapshots/<owner>/`, and forgotten with its owner.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::git::{git, git_raw, git_with, GitError};
use crate::names::CommitId;

/// How many snapshots this process has taken: what tells one's scratch
/// index from the next's.
static TAKEN: AtomicU64 = AtomicU64::new(0);

/// The refs snapshots are kept under.
const REFS: &str = "refs/nit/snapshots";
/// Who a snapshot says made it, and when. It is never pushed or shown
/// as a commit of the branch: a fixed name means one can be made in a
/// repo with no identity set, and a fixed date that a snapshot is its
/// contents. The same worktree on the same `HEAD` is the same commit,
/// however often it is looked at, so a comment's lines stay on the
/// snapshot being looked at until the code changes.
const WHO: [(&str, &str); 6] = [
    ("GIT_AUTHOR_NAME", "nit"),
    ("GIT_AUTHOR_EMAIL", "nit@localhost"),
    ("GIT_AUTHOR_DATE", "2000-01-01T00:00:00+0000"),
    ("GIT_COMMITTER_NAME", "nit"),
    ("GIT_COMMITTER_EMAIL", "nit@localhost"),
    ("GIT_COMMITTER_DATE", "2000-01-01T00:00:00+0000"),
];
/// How every diff is asked for: the same shape whatever the person's git
/// config says (`diff.noprefix`, `diff.mnemonicPrefix`, a color or an
/// external diff tool), since what reads it is a program.
const DIFF: &[&str] = &[
    "diff",
    "--no-color",
    "--no-ext-diff",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("git said `{0}` for a commit")]
    NotACommit(String),
    #[error("{path}: {error}")]
    Io { path: PathBuf, error: io::Error },
}

/// A worktree as it was: every file, tracked or new, ignored ones aside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    commit: CommitId,
}

impl Snapshot {
    /// Snapshot the worktree at `worktree`, kept under `owner` (what it
    /// is forgotten with: a worktree's id, say).
    pub fn take(worktree: &Path, owner: &str) -> Result<Self, SnapshotError> {
        let index = Self::scratch_index(worktree)?;
        let made = Self::record(worktree, &index);
        let _ = fs::remove_file(&index);
        let commit = made?;
        git(
            worktree,
            &[
                "update-ref",
                &format!("{REFS}/{owner}/{commit}"),
                commit.as_str(),
            ],
        )?;
        Ok(Self { commit })
    }

    /// The snapshot that is `commit`, taken before.
    pub fn of(commit: CommitId) -> Self {
        Self { commit }
    }

    pub fn commit(&self) -> &CommitId {
        &self.commit
    }

    /// What the worktree had changed, as of this snapshot, since it forked
    /// from `base`: a unified diff.
    pub fn diff_from(&self, worktree: &Path, base: &str) -> Result<String, SnapshotError> {
        let fork = git(worktree, &["merge-base", base, self.commit.as_str()])?;
        Ok(git_raw(
            worktree,
            &[DIFF, &[&fork, self.commit.as_str()]].concat(),
        )?)
    }

    /// What changed between this snapshot and `later`: a unified diff.
    pub fn diff_to(&self, worktree: &Path, later: &Snapshot) -> Result<String, SnapshotError> {
        Ok(git_raw(
            worktree,
            &[DIFF, &[self.commit.as_str(), later.commit.as_str()]].concat(),
        )?)
    }

    /// Lines `start` to `end` (from 1, both included) of `path` as it was
    /// in this snapshot: what a line comment quotes. `None` if the file
    /// was not there or has fewer lines.
    pub fn lines(
        &self,
        worktree: &Path,
        path: &str,
        start: u32,
        end: u32,
    ) -> Result<Option<String>, SnapshotError> {
        let spec = format!("{}:{path}", self.commit);
        let text = match git_raw(worktree, &["show", &spec]) {
            Ok(text) => text,
            Err(GitError::Failed { .. }) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let lines: Vec<&str> = text.lines().collect();
        let (from, to) = (start.max(1) as usize - 1, end as usize);
        if start > end || to > lines.len() {
            return Ok(None);
        }
        Ok(Some(lines[from..to].join("\n")))
    }

    /// Whose snapshots `repo` keeps: each owner (a worktree's id), and how
    /// many snapshots it has.
    pub fn owners(repo: &Path) -> Result<Vec<(String, usize)>, SnapshotError> {
        let refs = git(
            repo,
            &["for-each-ref", "--format=%(refname)", &format!("{REFS}/")],
        )?;
        let mut owners: Vec<(String, usize)> = Vec::new();
        for name in refs.lines().filter(|l| !l.is_empty()) {
            let Some(owner) = name
                .strip_prefix(&format!("{REFS}/"))
                .and_then(|rest| rest.split('/').next())
            else {
                continue;
            };
            match owners.iter_mut().find(|(o, _)| o == owner) {
                Some((_, count)) => *count += 1,
                None => owners.push((owner.to_string(), 1)),
            }
        }
        Ok(owners)
    }

    /// Let git collect every snapshot kept under `owner`.
    pub fn forget(repo: &Path, owner: &str) -> Result<(), SnapshotError> {
        let refs = git(
            repo,
            &[
                "for-each-ref",
                "--format=%(refname)",
                &format!("{REFS}/{owner}/"),
            ],
        )?;
        for name in refs.lines().filter(|l| !l.is_empty()) {
            git(repo, &["update-ref", "-d", name])?;
        }
        Ok(())
    }

    /// The worktree's index, copied: `git add` into it changes nothing
    /// anyone else reads. Starting from the real one keeps what is
    /// staged.
    fn scratch_index(worktree: &Path) -> Result<PathBuf, SnapshotError> {
        let real = PathBuf::from(git(
            worktree,
            &["rev-parse", "--path-format=absolute", "--git-path", "index"],
        )?);
        // One of its own for each snapshot: two taken at once in one
        // worktree (a diff read while a message is written) must not
        // share it.
        let scratch = real.with_file_name(format!(
            "nit-snapshot-{}-{}.index",
            process::id(),
            TAKEN.fetch_add(1, Ordering::Relaxed)
        ));
        if real.exists() {
            fs::copy(&real, &scratch).map_err(|error| SnapshotError::Io {
                path: scratch.clone(),
                error,
            })?;
        }
        Ok(scratch)
    }

    /// Every file into `index`, then a commit of it on top of `HEAD`.
    fn record(worktree: &Path, index: &Path) -> Result<CommitId, SnapshotError> {
        let mut env: Vec<(&str, &OsStr)> = vec![("GIT_INDEX_FILE", index.as_os_str())];
        env.extend(WHO.iter().map(|(name, value)| (*name, OsStr::new(value))));
        git_with(worktree, &env, &["add", "--all"])?;
        let tree = git_with(worktree, &env, &["write-tree"])?;
        let made = git_with(
            worktree,
            &env,
            &["commit-tree", &tree, "-p", "HEAD", "-m", "nit snapshot"],
        )?;
        CommitId::parse(&made).map_err(|_| SnapshotError::NotACommit(made))
    }
}
