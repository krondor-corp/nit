//! Where nit keeps an account's files.
//!
//! NOTE(canonical): every path nit chooses for itself comes from here,
//! so the daemon and the command line always agree.
//!
//! | What | Where |
//! |---|---|
//! | Config: `agents.toml`, a saved login | `$NIT_CONFIG_DIR`, else `$XDG_CONFIG_HOME/nit`, else `~/.config/nit` |
//! | Data: the database, logs, workers' files | `$NIT_DATA_DIR`, else `$XDG_DATA_HOME/nit`, else `~/.local/share/nit` |
//! | The daemon's socket | `$NIT_SOCKET`, else `nit.sock` in the data directory |

use std::env;
use std::path::PathBuf;

const SOCKET_FILE: &str = "nit.sock";
/// The variable that says where the daemon's socket is. A worker's
/// session is started with it set.
pub const SOCKET_ENV: &str = "NIT_SOCKET";

fn non_empty(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn home() -> Option<PathBuf> {
    non_empty("HOME")
}

/// What the account sets: `agents.toml`, a saved login.
pub fn config_dir() -> Option<PathBuf> {
    non_empty("NIT_CONFIG_DIR")
        .or_else(|| non_empty("XDG_CONFIG_HOME").map(|dir| dir.join("nit")))
        .or_else(|| home().map(|home| home.join(".config").join("nit")))
}

/// What the daemon keeps: the database, its log, workers' files.
pub fn data_dir() -> Option<PathBuf> {
    non_empty("NIT_DATA_DIR")
        .or_else(|| non_empty("XDG_DATA_HOME").map(|dir| dir.join("nit")))
        .or_else(|| home().map(|home| home.join(".local").join("share").join("nit")))
}

/// The unix socket the daemon listens on and the command line calls.
pub fn socket_path() -> Option<PathBuf> {
    non_empty(SOCKET_ENV).or_else(|| data_dir().map(|dir| dir.join(SOCKET_FILE)))
}
