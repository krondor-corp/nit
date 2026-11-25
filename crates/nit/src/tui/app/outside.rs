//! [`Outside`] — what has to happen off the TUI's screen: your editor,
//! or a worker's session.

use super::compose::Compose;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outside {
    /// Write something in your editor, opened with `template`.
    Write { compose: Compose, template: String },
    /// Run a command: opening a worker's session. One that
    /// `takes_terminal` gets the screen until it exits.
    Run {
        command: Vec<String>,
        takes_terminal: bool,
    },
}
