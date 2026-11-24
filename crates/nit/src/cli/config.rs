//! The saved login for a daemon at an address: `<config dir>/login.toml`.
//!
//! The config dir is `nit_core::paths::config_dir`'s. The file holds an API key, so it is written readable
//! by its owner only.

use std::fs;
use std::io::{self, ErrorKind};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use nit_core::agents::{carry_over, LOGIN_FILE};
use nit_core::paths::config_dir;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// The server this machine is logged in to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// The key the login minted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("could not work out a config directory: set NIT_CONFIG_DIR or HOME")]
    NoConfigDir,
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{path}: {msg}")]
    Parse { path: PathBuf, msg: String },
    #[error("could not write the config: {0}")]
    Serialize(#[from] toml::ser::Error),
}

pub fn config_path() -> Result<PathBuf, ConfigError> {
    let dir = config_dir().ok_or(ConfigError::NoConfigDir)?;
    carry_over(&dir).map_err(|e| ConfigError::Parse {
        path: dir.clone(),
        msg: e.to_string(),
    })?;
    Ok(dir.join(LOGIN_FILE))
}

pub fn load() -> Result<Config, ConfigError> {
    let path = config_path()?;
    match fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text).map_err(|e| ConfigError::Parse {
            path,
            msg: e.to_string(),
        }),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Config::default()),
        Err(source) => Err(ConfigError::Io { path, source }),
    }
}

pub fn save(config: &Config) -> Result<PathBuf, ConfigError> {
    let path = config_path()?;
    let io = |source| ConfigError::Io {
        path: path.clone(),
        source,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io)?;
    }
    fs::write(&path, toml::to_string_pretty(config)?).map_err(io)?;
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(io)?;
    Ok(path)
}
