//! [`Outside`] — what has to happen off the TUI's screen: your editor,
//! a worker's session, or your browser.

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
    /// Open `url` in the browser of whoever is at the terminal, else put
    /// it on their clipboard. `what` names it.
    Browse { what: String, url: String },
}
