//! [`AppPaths`] — where nit keeps a user's files.
//!
//! NOTE(canonical): every path nit chooses for itself is an accessor
//! here, so the daemon and the command line always agree. It is resolved
//! from the environment once, in `main`, and passed down: nothing below
//! `main` reads one of these variables, so a test points any code at
//! temporary directories by handing it an `AppPaths` of its own.
//!
//! | What | Where |
//! |---|---|
//! | Config: `config.toml`, `prompt.md` | `$NIT_CONFIG_DIR`, else `$XDG_CONFIG_HOME/nit`, else `~/.config/nit` |
//! | Data: the database, the daemon's log, workers' files | `$NIT_DATA_DIR`, else `$XDG_DATA_HOME/nit`, else `~/.local/share/nit` |
//! | The daemon's socket | `$NIT_SOCKET`, else `nit.sock` in the data directory |

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{self, Path, PathBuf};

/// The variable that says where the daemon's socket is. A worker's
/// session is started with it set.
pub const SOCKET_ENV: &str = "NIT_SOCKET";
/// The variable that says where nit keeps its config.
pub const CONFIG_ENV: &str = "NIT_CONFIG_DIR";
/// The variable that says where the daemon keeps its data.
pub const DATA_ENV: &str = "NIT_DATA_DIR";

/// Where nit keeps its own files, as opposed to the user's repos and
/// worktrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    /// What the user sets.
    config: PathBuf,
    /// What the daemon keeps.
    data: PathBuf,
    /// The unix socket the daemon listens on and commands call.
    socket: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum PathsError {
    #[error(
        "could not work out where nit keeps its files: set HOME, or {CONFIG_ENV} and {DATA_ENV}"
    )]
    NoHome,
    #[error("could not read the current directory: {0}")]
    Cwd(#[from] io::Error),
}

/// What [`AppPaths::resolve`] goes by: the environment, passed in.
#[derive(Default)]
struct Roots {
    config: Option<OsString>,
    xdg_config: Option<OsString>,
    data: Option<OsString>,
    xdg_data: Option<OsString>,
    socket: Option<OsString>,
    home: Option<OsString>,
}

impl AppPaths {
    /// Resolve from the environment. Called once, by `main`. A relative
    /// path is taken from the current directory, so what is handed down
    /// means the same thing wherever it ends up being used.
    pub fn from_env() -> Result<Self, PathsError> {
        let paths = Self::resolve(Roots {
            config: env::var_os(CONFIG_ENV),
            xdg_config: env::var_os("XDG_CONFIG_HOME"),
            data: env::var_os(DATA_ENV),
            xdg_data: env::var_os("XDG_DATA_HOME"),
            socket: env::var_os(SOCKET_ENV),
            home: env::var_os("HOME"),
        })?;
        Ok(Self {
            config: path::absolute(paths.config)?,
            data: path::absolute(paths.data)?,
            socket: path::absolute(paths.socket)?,
        })
    }

    /// The layout the binary would use if `XDG_CONFIG_HOME` and
    /// `XDG_DATA_HOME` were these roots: how tests get the real layout
    /// under temporary directories.
    pub fn under(config_home: &Path, data_home: &Path) -> Self {
        let data = data_home.join("nit");
        Self {
            config: config_home.join("nit"),
            socket: data.join("nit.sock"),
            data,
        }
    }

    /// [`Self::from_env`] with the environment passed in. An empty value
    /// counts as unset.
    fn resolve(roots: Roots) -> Result<Self, PathsError> {
        let set = |value: Option<OsString>| value.filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = set(roots.home);
        let config = set(roots.config)
            .or_else(|| set(roots.xdg_config).map(|dir| dir.join("nit")))
            .or_else(|| home.as_ref().map(|home| home.join(".config").join("nit")))
            .ok_or(PathsError::NoHome)?;
        let data = set(roots.data)
            .or_else(|| set(roots.xdg_data).map(|dir| dir.join("nit")))
            .or_else(|| {
                home.as_ref()
                    .map(|home| home.join(".local").join("share").join("nit"))
            })
            .ok_or(PathsError::NoHome)?;
        let socket = set(roots.socket).unwrap_or_else(|| data.join("nit.sock"));
        Ok(Self {
            config,
            data,
            socket,
        })
    }

    /// Make the two directories. Best effort is the caller's to choose.
    pub fn ensure(&self) -> io::Result<()> {
        fs::create_dir_all(&self.config)?;
        fs::create_dir_all(&self.data)?;
        // nit's data is this account's alone.
        fs::set_permissions(&self.data, fs::Permissions::from_mode(0o700))
    }

    // ── config ──

    /// What the user sets.
    pub fn config_dir(&self) -> &Path {
        &self.config
    }

    /// `config.toml`: harnesses, agents, each repo's pickup rules.
    pub fn config_file(&self) -> PathBuf {
        self.config.join("config.toml")
    }

    /// `prompt.md`: the user's own system prompt for workers, if it
    /// has written one.
    pub fn prompt_file(&self) -> PathBuf {
        self.config.join("prompt.md")
    }

    // ── data ──

    /// What the daemon keeps.
    pub fn data_dir(&self) -> &Path {
        &self.data
    }

    /// `nit.db`: the SQLite database.
    pub fn database(&self) -> PathBuf {
        self.data.join("nit.db")
    }

    /// `daemon.lock`: held by the daemon for as long as it runs, with its
    /// pid in it. What makes it the only one on this data.
    pub fn daemon_lock(&self) -> PathBuf {
        self.data.join("daemon.lock")
    }

    /// `daemon.log`: what a daemon started in the background writes.
    pub fn daemon_log(&self) -> PathBuf {
        self.data.join("daemon.log")
    }

    /// `workers/`: the files each worker's session reads as it starts.
    pub fn workers_dir(&self) -> PathBuf {
        self.data.join("workers")
    }

    /// `transcripts/`: each worker's sessions' transcripts, as their
    /// harness wrote them, kept when a session ends
    /// (`transcripts/<worker>/<session>.jsonl`).
    pub fn transcripts_dir(&self) -> PathBuf {
        self.data.join("transcripts")
    }

    // ── socket ──

    /// The unix socket the daemon listens on and commands call.
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    // ── environment ──

    /// The environment variables a process started outside nit (such as
    /// a harness's MCP server) needs to reach this daemon. Empty when
    /// these are the account's default paths.
    pub fn env(&self) -> BTreeMap<&'static str, String> {
        self.env_against(Self::defaults_from_env().as_ref())
    }

    /// What this account's paths would be with none of nit's own
    /// variables set (`NIT_CONFIG_DIR`, `NIT_DATA_DIR`, `NIT_SOCKET`).
    fn defaults_from_env() -> Option<Self> {
        let paths = Self::resolve(Roots {
            xdg_config: env::var_os("XDG_CONFIG_HOME"),
            xdg_data: env::var_os("XDG_DATA_HOME"),
            home: env::var_os("HOME"),
            ..Default::default()
        })
        .ok()?;
        Some(Self {
            config: path::absolute(paths.config).ok()?,
            data: path::absolute(paths.data).ok()?,
            socket: path::absolute(paths.socket).ok()?,
        })
    }

    fn env_against(&self, defaults: Option<&Self>) -> BTreeMap<&'static str, String> {
        let mut vars = BTreeMap::new();
        if defaults == Some(self) {
            return vars;
        }
        if defaults.is_none_or(|d| self.config != d.config) {
            vars.insert(CONFIG_ENV, self.config.to_string_lossy().into_owned());
        }
        if defaults.is_none_or(|d| self.data != d.data) {
            vars.insert(DATA_ENV, self.data.to_string_lossy().into_owned());
        }
        if self.socket != self.data.join("nit.sock") {
            vars.insert(SOCKET_ENV, self.socket.to_string_lossy().into_owned());
        }
        vars
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(pairs: &[(&str, &str)]) -> Roots {
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        };
        Roots {
            config: get("config"),
            xdg_config: get("xdg_config"),
            data: get("data"),
            xdg_data: get("xdg_data"),
            socket: get("socket"),
            home: get("home"),
        }
    }

    #[test]
    fn with_only_a_home_everything_is_under_it() {
        let paths = AppPaths::resolve(roots(&[("home", "/h")])).unwrap();
        assert_eq!(paths.config_file(), Path::new("/h/.config/nit/config.toml"));
        assert_eq!(paths.database(), Path::new("/h/.local/share/nit/nit.db"));
        assert_eq!(paths.socket(), Path::new("/h/.local/share/nit/nit.sock"));
    }

    #[test]
    fn nits_own_variables_win_over_xdg_which_wins_over_home() {
        let paths = AppPaths::resolve(roots(&[
            ("home", "/h"),
            ("xdg_config", "/xc"),
            ("xdg_data", "/xd"),
            ("data", "/d"),
        ]))
        .unwrap();
        assert_eq!(paths.config_dir(), Path::new("/xc/nit"));
        assert_eq!(paths.data_dir(), Path::new("/d"));
    }

    #[test]
    fn the_socket_follows_the_data_directory_unless_it_is_named() {
        let follows = AppPaths::resolve(roots(&[("home", "/h"), ("data", "/d")])).unwrap();
        assert_eq!(follows.socket(), Path::new("/d/nit.sock"));
        let named =
            AppPaths::resolve(roots(&[("home", "/h"), ("data", "/d"), ("socket", "/s")])).unwrap();
        assert_eq!(named.socket(), Path::new("/s"));
    }

    #[test]
    fn an_empty_variable_counts_as_unset() {
        let paths = AppPaths::resolve(roots(&[("home", "/h"), ("data", "")])).unwrap();
        assert_eq!(paths.data_dir(), Path::new("/h/.local/share/nit"));
    }

    #[test]
    fn with_nothing_to_go_by_it_says_what_to_set() {
        let err = AppPaths::resolve(Roots::default()).unwrap_err();
        assert!(err.to_string().contains("NIT_DATA_DIR"), "{err}");
    }

    #[test]
    fn the_test_layout_is_the_real_one_under_two_roots() {
        let paths = AppPaths::under(Path::new("/c"), Path::new("/d"));
        assert_eq!(paths.config_file(), Path::new("/c/nit/config.toml"));
        assert_eq!(paths.socket(), Path::new("/d/nit/nit.sock"));
    }

    #[test]
    fn default_paths_need_no_env_and_non_default_paths_name_what_differs() {
        let defaults = AppPaths::resolve(roots(&[("home", "/h")])).unwrap();
        assert!(defaults.env_against(Some(&defaults)).is_empty());

        let moved = AppPaths::resolve(roots(&[
            ("home", "/h"),
            ("config", "/other/cfg"),
            ("data", "/other/data"),
        ]))
        .unwrap();
        assert_eq!(
            moved.env_against(Some(&defaults)),
            BTreeMap::from([
                (CONFIG_ENV, "/other/cfg".to_string()),
                (DATA_ENV, "/other/data".to_string()),
            ])
        );

        let custom_socket =
            AppPaths::resolve(roots(&[("home", "/h"), ("socket", "/tmp/nit.sock")])).unwrap();
        assert_eq!(
            custom_socket.env_against(Some(&defaults)),
            BTreeMap::from([(SOCKET_ENV, "/tmp/nit.sock".to_string())])
        );

        let all_custom = AppPaths::resolve(roots(&[
            ("home", "/h"),
            ("config", "/other/cfg"),
            ("data", "/other/data"),
            ("socket", "/tmp/nit.sock"),
        ]))
        .unwrap();
        assert_eq!(
            all_custom.env_against(Some(&defaults)),
            BTreeMap::from([
                (CONFIG_ENV, "/other/cfg".to_string()),
                (DATA_ENV, "/other/data".to_string()),
                (SOCKET_ENV, "/tmp/nit.sock".to_string()),
            ])
        );

        assert_eq!(
            moved.env_against(None),
            BTreeMap::from([
                (CONFIG_ENV, "/other/cfg".to_string()),
                (DATA_ENV, "/other/data".to_string()),
            ])
        );
    }
}
