//! [`Setup`] — what a new worktree of a repo gets: where its branch forks
//! from, the untracked files copied in, and a command run in it. The
//! daemon's config holds it, per repo (`[repos.<name>]`); a checkout is
//! handed it, and reads no file of its own.

/// How a repo's new worktrees are set up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setup {
    /// What a new branch forks from. Unset: the remote's default branch,
    /// else the main checkout's.
    pub base: Option<String>,
    /// Paths (relative to the repo root) copied into a new worktree: the
    /// untracked files a checkout needs, like `.env`.
    pub copy: Vec<String>,
    /// A shell command run in a new worktree once it exists.
    pub on_create: Option<String>,
}
