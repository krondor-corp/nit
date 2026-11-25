//! [`Row`] — one line of a diff as the TUI shows it.

/// What a row of the diff pane is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    /// The worker itself, above every file: where threads on no code
    /// are.
    Worker,
    /// A file's header, with what changed in it.
    File { added: usize, removed: usize },
    /// `@@ -a,b +c,d @@`, as git wrote it.
    Hunk(String),
    /// A line of code: in both sides, added, or removed.
    Line(Change),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Context,
    Added,
    Removed,
}

/// One row of the diff pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: RowKind,
    /// The file it is in, relative to the worktree. None on the worker
    /// row.
    pub path: Option<String>,
    /// Its number in the old file (a removed or unchanged line).
    pub old: Option<u32>,
    /// Its number in the new file (an added or unchanged line): what a
    /// line comment is on.
    pub new: Option<u32>,
    /// The code, without the leading `+`, `-` or space.
    pub text: String,
}

impl Row {
    pub fn worker() -> Self {
        Self {
            kind: RowKind::Worker,
            path: None,
            old: None,
            new: None,
            text: String::new(),
        }
    }

    pub fn is_line(&self) -> bool {
        matches!(self.kind, RowKind::Line(_))
    }
}
