//! [`Commit`] — a commit as a person reads one in passing: its id, when,
//! and its subject.

use std::path::Path;

use crate::git::{git, GitError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// Its full id.
    pub id: String,
    /// When it was committed, RFC 3339.
    pub at: String,
    /// Its message's first line.
    pub subject: String,
}

impl Commit {
    /// The newest commit in the worktree at `dir` since `base`: what its
    /// branch has added. None when it has added nothing yet.
    pub fn last_since(dir: &Path, base: &str) -> Result<Option<Self>, GitError> {
        let range = format!("{base}..HEAD");
        let line = git(dir, &["log", "-1", "--format=%H%x1f%cI%x1f%s", &range])?;
        let mut parts = line.splitn(3, '\u{1f}');
        let (Some(id), Some(at), Some(subject)) = (parts.next(), parts.next(), parts.next()) else {
            return Ok(None);
        };
        Ok(Some(Self {
            id: id.to_string(),
            at: at.to_string(),
            subject: subject.to_string(),
        }))
    }
}
