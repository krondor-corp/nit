//! The multiplexer contract: start a session, type into it, tell if it's
//! alive (or list those that are), end it, and say how a person gets into it.
//!
//! nit does not carry terminals. A worker's agent runs in a session of a
//! multiplexer that is already good at being reached from elsewhere; nit
//! only needs these things from it.
//!
//! NOTE(canonical): everything nit asks of a multiplexer is a method on
//! [`Multiplexer`]. Supporting another one is another impl, chosen in
//! [`from_config`].

pub mod memory;
mod opening;
pub mod rex;
pub mod tmux;

use std::env;
use std::io;
use std::path::Path;
use std::process::Output;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use nit_core::config::{MuxKind, MuxKindParseError};
use tokio::process::Command;
use tokio::time::timeout;

pub use memory::Memory;
pub use opening::Opening;
pub use rex::Rex;
pub use tmux::Tmux;

/// What to start: a shell command line, in a directory, under a name a
/// person will recognise in their multiplexer.
#[derive(Debug, Clone, Copy)]
pub struct Launch<'a> {
    /// What this session belongs with: the worker's repo. A multiplexer
    /// that can nest keeps a group's sessions together.
    pub group: &'a str,
    /// What it is called within its group: the worker's branch.
    pub label: &'a str,
    pub cwd: &'a Path,
    /// A `sh` command line.
    pub command: &'a str,
}

#[derive(Debug, thiserror::Error)]
pub enum MuxError {
    #[error("could not run {program}: {error}")]
    Spawn {
        program: &'static str,
        error: io::Error,
    },
    /// The multiplexer ran and said no. `output` is its own words.
    #[error("{command}: {output}")]
    Failed { command: String, output: String },
    #[error("{program} answered with something unexpected: {what}")]
    Unexpected { program: &'static str, what: String },
    #[error("NIT_MUX: {0}")]
    Unknown(#[from] MuxKindParseError),
    #[error("{command} did not answer within {}s", ANSWERS_WITHIN.as_secs())]
    TimedOut { command: String },
}

/// How long a multiplexer has to answer. One that hangs must not hold
/// every listing, delivery and setup with it.
const ANSWERS_WITHIN: Duration = Duration::from_secs(15);

#[async_trait]
pub trait Multiplexer: Send + Sync {
    /// What workers record their session as being in: `rex`, `tmux`.
    fn name(&self) -> &'static str;

    /// Start a detached session. Returns what this multiplexer calls it,
    /// which is what the other methods take.
    async fn start(&self, launch: &Launch<'_>) -> Result<String, MuxError>;

    /// Type `text` into the session and press Enter.
    async fn send(&self, session: &str, text: &str) -> Result<(), MuxError>;

    /// Whether the session still exists. A session ends when its command
    /// does.
    async fn alive(&self, session: &str) -> Result<bool, MuxError>;

    /// Every session there is now, as [`start`](Self::start) named it:
    /// one listing, for looking at every worker at once.
    async fn running(&self) -> Result<Vec<String>, MuxError>;

    /// End the session. Ending one that is already gone is not an error.
    async fn kill(&self, session: &str) -> Result<(), MuxError>;

    /// How a person on this machine gets into the session: `in_tmux`
    /// when they are inside tmux already.
    async fn open(&self, session: &str, in_tmux: bool) -> Result<Opening, MuxError>;
}

/// The multiplexer the server was configured with: `kind` is `NIT_MUX`,
/// `server` is `NIT_MUX_SERVER` (Rex's `--server`, tmux's `-L` socket).
pub fn from_config(kind: MuxKind, server: Option<String>) -> Arc<dyn Multiplexer> {
    match kind {
        MuxKind::Rex => Arc::new(Rex::new(server)),
        MuxKind::Tmux => Arc::new(Tmux::new(server)),
    }
}

/// Whether `program` is on this process's `PATH`, to be run.
pub fn installed(program: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// Run `program args`; its output, or what it said when it failed.
async fn run(program: &'static str, args: &[&str]) -> Result<Output, MuxError> {
    let command = || format!("{program} {}", args.join(" "));
    let asked = Command::new(program).args(args).kill_on_drop(true).output();
    let output = timeout(ANSWERS_WITHIN, asked)
        .await
        .map_err(|_| MuxError::TimedOut { command: command() })?
        .map_err(|error| MuxError::Spawn { program, error })?;
    if output.status.success() {
        return Ok(output);
    }
    let mut said = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if said.is_empty() {
        said = String::from_utf8_lossy(&output.stdout).trim().to_string();
    }
    Err(MuxError::Failed {
        command: command(),
        output: said,
    })
}
