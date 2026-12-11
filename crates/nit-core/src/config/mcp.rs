//! [`Mcp`] — nit's MCP server installed in a harness's own config, so
//! every session of that harness gets nit's tools, the user's own
//! included. Workers get it on their command line whether or not it is
//! installed, where the harness has words for that
//! (`Provider::mcp_words`); where it has none, a worker needs it
//! installed ([`Mcp::require_current`]).
//!
//! The harness installs it itself (`claude mcp add-json`): its config
//! file is the harness's state, rewritten while sessions run, so nit
//! reads it and never writes it.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use super::harness::{Harness, MCP_SERVER};
use super::hooks::Installed;
use crate::paths::AppPaths;

#[derive(Debug, thiserror::Error)]
pub enum McpError {
    #[error("could not work out where the harness lists its MCP servers: set HOME")]
    NoFile,
    #[error("{path}: {msg}")]
    Unreadable { path: PathBuf, msg: String },
    #[error("could not run `{bin}`: {error}")]
    Run { bin: String, error: io::Error },
    #[error("`{bin} {args}` failed: {said}")]
    Refused {
        bin: String,
        args: String,
        said: String,
    },
    #[error(
        "nit's MCP server is {installed} in {path}: a worker's agent has no nit tools \
         without it. Run `nit config agent setup`"
    )]
    NotCurrent {
        path: PathBuf,
        installed: &'static str,
    },
}

/// nit's MCP server in one harness's config, as it is now.
///
/// When a daemon is not at the account's default paths, its entry
/// carries the environment that reaches it (`AppPaths::env`), and
/// `installed` expects that same environment. Where two daemons share a
/// harness's MCP config (such as Antigravity's single account-wide
/// file), the last one to run `install` wins and the other reports the
/// entry as `outdated`.
#[derive(Debug, Clone)]
pub struct Mcp {
    harness: Harness,
    path: PathBuf,
    /// What this daemon expects under nit's name.
    expected: Value,
    /// What is installed under nit's name, if anything.
    installed: Option<Value>,
}

impl Mcp {
    pub fn load(harness: &Harness, paths: &AppPaths) -> Result<Self, McpError> {
        let provider = harness.provider();
        let path = provider
            .mcp_file(harness.config_dir())
            .ok_or(McpError::NoFile)?;
        let expected = provider.mcp_server(&paths.env());
        let installed = Self::read(&path)?;
        Ok(Self {
            harness: harness.clone(),
            path,
            expected,
            installed,
        })
    }

    /// That nit's MCP server is installed in `harness` as this daemon
    /// installs it: what a worker needs of a harness that cannot be
    /// given it for one session.
    pub fn require_current(harness: &Harness, paths: &AppPaths) -> Result<(), McpError> {
        let mcp = Self::load(harness, paths)?;
        match mcp.installed() {
            Installed::Current => Ok(()),
            other => Err(McpError::NotCurrent {
                path: mcp.path,
                installed: other.word(),
            }),
        }
    }

    /// The file the harness lists its MCP servers in.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn installed(&self) -> Installed {
        match &self.installed {
            None => Installed::Missing,
            Some(server) if *server == self.expected => Installed::Current,
            Some(_) => Installed::Outdated,
        }
    }

    /// Install it, replacing one an older nit or another daemon
    /// installed. Whether anything changed.
    pub fn install(&mut self) -> Result<bool, McpError> {
        if self.installed() == Installed::Current {
            return Ok(false);
        }
        let provider = self.harness.provider();
        if self.installed.is_some() {
            self.run(provider.mcp_remove_args(MCP_SERVER))?;
        }
        self.run(provider.mcp_add_args(MCP_SERVER, &self.expected))?;
        self.installed = Self::read(&self.path)?;
        Ok(true)
    }

    /// Uninstall it. Whether anything changed.
    pub fn remove(&mut self) -> Result<bool, McpError> {
        if self.installed.is_none() {
            return Ok(false);
        }
        self.run(self.harness.provider().mcp_remove_args(MCP_SERVER))?;
        self.installed = Self::read(&self.path)?;
        Ok(true)
    }

    /// What is installed under nit's name in the file at `path`. A file
    /// that isn't there lists nothing, nor does an empty one, which is
    /// how Antigravity leaves its own before a server is added.
    fn read(path: &Path) -> Result<Option<Value>, McpError> {
        let text = match fs::read_to_string(path) {
            Ok(text) if text.trim().is_empty() => return Ok(None),
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(McpError::Unreadable {
                    path: path.to_path_buf(),
                    msg: e.to_string(),
                })
            }
        };
        let state: Value = serde_json::from_str(&text).map_err(|e| McpError::Unreadable {
            path: path.to_path_buf(),
            msg: e.to_string(),
        })?;
        Ok(state
            .get("mcpServers")
            .and_then(|servers| servers.get(MCP_SERVER))
            .cloned())
    }

    /// Run the harness with `args`, pointed at its config directory.
    fn run(&self, args: Vec<String>) -> Result<(), McpError> {
        let bin = self.harness.bin().to_string();
        let mut command = Command::new(&bin);
        command.args(&args);
        let config_env = self.harness.provider().config_env();
        if let (Some(variable), Some(dir)) = (config_env, self.harness.config_dir()) {
            command.env(variable, dir);
        }
        let output = command.output().map_err(|error| McpError::Run {
            bin: bin.clone(),
            error,
        })?;
        if output.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(McpError::Refused {
            bin,
            args: args.join(" "),
            said,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::config::Provider;
    use crate::paths::{CONFIG_ENV, DATA_ENV};

    #[test]
    fn a_missing_or_empty_file_lists_nothing_and_a_broken_one_is_said() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mcp_config.json");
        assert_eq!(Mcp::read(&file).unwrap(), None);
        fs::write(&file, "").unwrap();
        assert_eq!(Mcp::read(&file).unwrap(), None);
        fs::write(&file, r#"{"mcpServers":{"nit":{"command":"nit"}}}"#).unwrap();
        assert_eq!(Mcp::read(&file).unwrap(), Some(json!({ "command": "nit" })));
        fs::write(&file, "{").unwrap();
        let error = Mcp::read(&file).unwrap_err().to_string();
        assert!(error.contains("mcp_config.json"), "{error}");
    }

    #[test]
    fn a_non_default_daemon_rejects_a_bare_or_other_daemon_entry_until_bound_to_itself() {
        let dir = tempfile::tempdir().unwrap();
        let claude_dir = dir.path().join("claude");
        fs::create_dir_all(&claude_dir).unwrap();
        let file = claude_dir.join(".claude.json");

        let paths = AppPaths::under(&dir.path().join("cfg"), &dir.path().join("data"));
        let other = AppPaths::under(
            &dir.path().join("other-cfg"),
            &dir.path().join("other-data"),
        );
        let harness = Harness::new(
            Provider::ClaudeCode,
            "claude".into(),
            Some(claude_dir),
            None,
        );

        // Bare entry: outdated for a non-default daemon.
        fs::write(
            &file,
            json!({
                "mcpServers": {
                    "nit": { "type": "stdio", "command": "nit", "args": ["mcp", "serve"] }
                }
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            Mcp::load(&harness, &paths).unwrap().installed(),
            Installed::Outdated
        );
        assert!(Mcp::require_current(&harness, &paths).is_err());

        // Bound to another daemon: outdated for this one, current for the other.
        fs::write(
            &file,
            json!({
                "mcpServers": {
                    "nit": {
                        "type": "stdio",
                        "command": "nit",
                        "args": ["mcp", "serve"],
                        "env": {
                            CONFIG_ENV: other.config_dir().to_string_lossy(),
                            DATA_ENV: other.data_dir().to_string_lossy(),
                        }
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            Mcp::load(&harness, &paths).unwrap().installed(),
            Installed::Outdated
        );
        assert_eq!(
            Mcp::load(&harness, &other).unwrap().installed(),
            Installed::Current
        );

        // Bound to this daemon: current.
        fs::write(
            &file,
            json!({
                "mcpServers": {
                    "nit": {
                        "type": "stdio",
                        "command": "nit",
                        "args": ["mcp", "serve"],
                        "env": {
                            CONFIG_ENV: paths.config_dir().to_string_lossy(),
                            DATA_ENV: paths.data_dir().to_string_lossy(),
                        }
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            Mcp::load(&harness, &paths).unwrap().installed(),
            Installed::Current
        );
        assert!(Mcp::require_current(&harness, &paths).is_ok());
    }
}
