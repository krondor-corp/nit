//! Where the account's config is kept, and carrying files over from
//! before they had their present names.

use std::fs;
use std::path::{Path, PathBuf};

use super::ConfigError;
use crate::paths;

/// The config file, in the account's nit config directory.
pub const CONFIG_FILE: &str = "config.toml";
/// What it was called when it held only harnesses and agents.
const LEGACY_FILE: &str = "agents.toml";
/// A login nit once saved for a daemon reached over TCP. It was called
/// `config.toml`; it is moved aside so the name is free.
const LOGIN_FILE: &str = "login.toml";

/// Where the config is, whether or not it exists.
pub fn config_path() -> Result<PathBuf, ConfigError> {
    let dir = paths::config_dir().ok_or(ConfigError::NoConfigDir)?;
    carry_over(&dir)?;
    Ok(dir.join(CONFIG_FILE))
}

/// Move files from before they had their present names.
///
/// NOTE(canonical): the one place old file names are known.
pub(super) fn carry_over(dir: &Path) -> Result<(), ConfigError> {
    let moved = |from: &Path, to: &Path| {
        fs::rename(from, to).map_err(|source| ConfigError::Io {
            path: from.to_path_buf(),
            source,
        })
    };
    let config = dir.join(CONFIG_FILE);
    let login = dir.join(LOGIN_FILE);
    if !login.exists() && is_a_login(&config) {
        moved(&config, &login)?;
    }
    let legacy = dir.join(LEGACY_FILE);
    if !config.exists() && legacy.exists() {
        moved(&legacy, &config)?;
    }
    Ok(())
}

/// Whether the file at `path` is a saved login: nothing in it but a
/// server and a key.
fn is_a_login(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return false;
    };
    !table.is_empty() && table.keys().all(|key| key == "server" || key == "api_key")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_from_before_their_present_names_are_carried_over() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        fs::write(
            at(CONFIG_FILE),
            "server = \"http://x\"\napi_key = \"nit_k\"\n",
        )
        .unwrap();
        fs::write(
            at(LEGACY_FILE),
            "[harnesses.h]\nprovider = \"claude-code\"\n",
        )
        .unwrap();

        carry_over(dir.path()).unwrap();
        assert!(fs::read_to_string(at(LOGIN_FILE))
            .unwrap()
            .contains("nit_k"));
        let config = fs::read_to_string(at(CONFIG_FILE)).unwrap();
        assert!(config.contains("[harnesses.h]"), "{config}");
        assert!(!at(LEGACY_FILE).exists());

        // Done once: a config that is there is never replaced.
        fs::write(at(LEGACY_FILE), "default = \"x\"\n").unwrap();
        carry_over(dir.path()).unwrap();
        assert_eq!(fs::read_to_string(at(CONFIG_FILE)).unwrap(), config);
    }
}
