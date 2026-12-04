//! [`Anchor`] — what a comment is on: the worker, a file, or lines.

use std::fmt;

use nit_api::threads::Lines;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    Worker,
    File(String),
    Lines { path: String, lines: Lines },
}

/// Why what is selected can't be commented on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AnchorError {
    #[error("a hunk's header is not code: move to a line, or to the file's header")]
    Hunk,
    #[error("nothing selected is code")]
    NoCode,
    #[error("a comment is on one file: select within one")]
    Files,
    #[error("those lines were removed: comment on the file, from its header")]
    Removed,
}

impl Anchor {
    pub fn path(&self) -> Option<&str> {
        match self {
            Anchor::Worker => None,
            Anchor::File(path) | Anchor::Lines { path, .. } => Some(path),
        }
    }

    pub fn lines(&self) -> Option<Lines> {
        match self {
            Anchor::Lines { lines, .. } => Some(*lines),
            _ => None,
        }
    }
}

impl fmt::Display for Anchor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // The worker as a whole: nothing to name.
            Anchor::Worker => Ok(()),
            Anchor::File(path) => f.write_str(path),
            Anchor::Lines { path, lines } if lines.start == lines.end => {
                write!(f, "{path}:{}", lines.start)
            }
            Anchor::Lines { path, lines } => write!(f, "{path}:{}-{}", lines.start, lines.end),
        }
    }
}
