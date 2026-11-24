//! Starting this account's daemon when a command needs it.
//!
//! The daemon is this same binary, run as `nit serve`. It is started in
//! the background with the environment of the shell that first needed
//! it, and keeps running after that shell is gone.

use std::env;
use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use nit_core::paths;

use crate::cli::ui;

/// Set to stop a command starting the daemon itself.
pub const NO_AUTOSTART_ENV: &str = "NIT_NO_AUTOSTART";
const LOG_FILE: &str = "daemon.log";
/// How long a daemon gets to answer on its socket.
const START_TIMEOUT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(50);

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("the nit daemon is not running: start it with `nit daemon start`")]
    NotRunning,
    #[error("could not work out where to keep the daemon's log: set NIT_DATA_DIR or HOME")]
    NoDataDir,
    #[error("could not start the nit daemon ({path}): {source}")]
    Spawn {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the nit daemon stopped as it started; its log is {}\n{tail}", log.display())]
    Died { log: PathBuf, tail: String },
    #[error("the nit daemon did not answer within {}s; its log is {}", START_TIMEOUT.as_secs(), log.display())]
    Silent { log: PathBuf },
}

/// Whether a daemon is answering on `socket`.
pub fn running(socket: &Path) -> bool {
    UnixStream::connect(socket).is_ok()
}

/// Where the daemon's output goes when it is started in the background.
pub fn log_path() -> Option<PathBuf> {
    paths::data_dir().map(|dir| dir.join(LOG_FILE))
}

/// Make sure a daemon is answering on `socket`, starting one if not.
pub fn ensure(socket: &Path) -> Result<(), StartError> {
    if running(socket) {
        return Ok(());
    }
    if env::var_os(NO_AUTOSTART_ENV).is_some_and(|v| !v.is_empty()) {
        return Err(StartError::NotRunning);
    }
    start(socket)
}

/// Start a daemon in the background and wait for it to answer.
pub fn start(socket: &Path) -> Result<(), StartError> {
    let log = log_path().ok_or(StartError::NoDataDir)?;
    let spawn = |path: &Path, source| StartError::Spawn {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent).map_err(|e| spawn(parent, e))?;
    }
    let out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map_err(|e| spawn(&log, e))?;
    let err = out.try_clone().map_err(|e| spawn(&log, e))?;
    let exe = env::current_exe().map_err(|e| spawn(Path::new("nit"), e))?;
    let mut child = Command::new(&exe)
        .args(["serve", "--detached"])
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        // Its own process group: a ctrl-c in this terminal is not for it.
        .process_group(0)
        .spawn()
        .map_err(|e| spawn(&exe, e))?;

    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if running(socket) {
            ui::progress(&format!(
                "started the nit daemon (pid {}, log {})",
                child.id(),
                log.display()
            ));
            return Ok(());
        }
        if let Ok(Some(_)) = child.try_wait() {
            return Err(StartError::Died {
                tail: tail(&log),
                log,
            });
        }
        sleep(POLL);
    }
    Err(StartError::Silent { log })
}

/// The last few lines of the log: why a daemon that died did.
fn tail(log: &Path) -> String {
    let text = fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(5)..].join("\n")
}
