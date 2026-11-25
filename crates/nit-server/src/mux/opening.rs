//! [`Opening`] — how a person gets into a session: a command they run.

/// A command a person runs to get into a session. nit only says what it
/// is: opening a session is the person's own terminal's business.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    /// The program, then its arguments.
    pub command: Vec<String>,
    /// Whether it holds the terminal it runs in until the person leaves
    /// the session, rather than returning at once.
    pub takes_terminal: bool,
}

impl Opening {
    pub fn new(command: &[&str], takes_terminal: bool) -> Self {
        Self {
            command: command.iter().map(ToString::to_string).collect(),
            takes_terminal,
        }
    }
}
