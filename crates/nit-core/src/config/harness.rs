//! Harnesses: the agent command lines nit knows how to drive.
//!
//! A [`Provider`] is what nit knows about one such program: what it is
//! called, how old a version it can work with, how it is told its model
//! and where its config is. A [`Harness`] is one install of a provider
//! on this machine: the program, and a pointer to its config.

use std::env;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::sh;

/// What sessions run to reach the daemon: the hooks, and the MCP bridge.
pub const NIT: &str = "nit";
/// The name nit's MCP server is installed under.
pub const MCP_SERVER: &str = "nit";

/// Which session of its harness a worker's agent runs in, by its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Session {
    /// A new one, under an id nit made: the worker's from then on.
    New(String),
    /// The one it had: the worker continues.
    Resume(String),
}

/// A command line nit knows. Claude Code is the one so far.
///
/// NOTE(canonical): everything nit knows about a harness's command line
/// is a method here. Adding a harness is adding a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    ClaudeCode,
}

impl Provider {
    /// What the provider is called in `config.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Provider::ClaudeCode => "claude-code",
        }
    }

    /// The program, as it is found on the PATH.
    pub fn bin(self) -> &'static str {
        match self {
            Provider::ClaudeCode => "claude",
        }
    }

    /// The oldest version nit works with: the hooks it installs, and the
    /// arguments it starts a session with, are all there from this one.
    pub fn min_version(self) -> Version {
        match self {
            Provider::ClaudeCode => Version([2, 0, 0]),
        }
    }

    /// The variable the program reads its config directory from.
    pub fn config_env(self) -> &'static str {
        match self {
            Provider::ClaudeCode => "CLAUDE_CONFIG_DIR",
        }
    }

    /// The arguments that pick `model`.
    pub fn model_args(self, model: &str) -> Vec<String> {
        match self {
            Provider::ClaudeCode => vec!["--model".to_string(), model.to_string()],
        }
    }

    /// The `sh` words that add the text of `file` to the session's
    /// system prompt. The file is read when the session starts.
    pub fn system_prompt_words(self, file: &Path) -> String {
        let file = file.to_string_lossy().replace('\'', r"'\''");
        match self {
            Provider::ClaudeCode => format!("--append-system-prompt \"$(cat '{file}')\""),
        }
    }

    /// How a session runs nit's MCP server: the `nit mcp serve` bridge
    /// to the daemon's socket, by name on the PATH as the hooks are, so
    /// upgrading nit needs nothing reinstalled.
    pub fn mcp_server(self) -> Value {
        match self {
            Provider::ClaudeCode => json!({
                "type": "stdio",
                "command": NIT,
                "args": ["mcp", "serve"],
            }),
        }
    }

    /// The `sh` words that run a worker's agent in its session: a new
    /// one under the id nit gave it, or the one it had, resumed.
    pub fn session_words(self, session: &Session) -> String {
        match (self, session) {
            (Provider::ClaudeCode, Session::New(id)) => format!("--session-id {}", sh::quote(id)),
            (Provider::ClaudeCode, Session::Resume(id)) => format!("--resume {}", sh::quote(id)),
        }
    }

    /// The `sh` words that give one session nit's MCP server, whatever
    /// its harness has installed.
    pub fn mcp_words(self) -> String {
        match self {
            Provider::ClaudeCode => {
                let config = json!({ "mcpServers": { MCP_SERVER: self.mcp_server() } });
                format!("--mcp-config {}", sh::quote(&config.to_string()))
            }
        }
    }

    /// The file the harness lists its installed MCP servers in, for a
    /// config directory (`None`: the user's own).
    pub fn mcp_file(self, config_dir: Option<&Path>) -> Option<PathBuf> {
        match self {
            Provider::ClaudeCode => match config_dir {
                Some(dir) => Some(dir.join(".claude.json")),
                None => match env::var_os(self.config_env()).filter(|v| !v.is_empty()) {
                    Some(dir) => Some(PathBuf::from(dir).join(".claude.json")),
                    None => env::var_os("HOME")
                        .filter(|v| !v.is_empty())
                        .map(|home| PathBuf::from(home).join(".claude.json")),
                },
            },
        }
    }

    /// Whether the harness has session `id`, made in `cwd`, under a
    /// config directory (`None`: the user's own): whether it can be
    /// resumed. Claude Code writes a session once it has been told
    /// something, under its directory's name with every character that is
    /// not a letter or digit as `-`, and resumes it only from there.
    pub fn has_session(self, config_dir: Option<&Path>, cwd: &Path, id: &str) -> bool {
        match self {
            Provider::ClaudeCode => {
                let home = match config_dir {
                    Some(dir) => Some(dir.to_path_buf()),
                    None => match env::var_os(self.config_env()).filter(|v| !v.is_empty()) {
                        Some(dir) => Some(PathBuf::from(dir)),
                        None => env::var_os("HOME")
                            .filter(|v| !v.is_empty())
                            .map(|home| PathBuf::from(home).join(".claude")),
                    },
                };
                let named: String = cwd
                    .to_string_lossy()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect();
                home.is_some_and(|home| {
                    home.join("projects")
                        .join(named)
                        .join(format!("{id}.jsonl"))
                        .is_file()
                })
            }
        }
    }

    /// The arguments that install `server` for every session, under
    /// `name`. An installed one of that name must be removed first.
    pub fn mcp_add_args(self, name: &str, server: &Value) -> Vec<String> {
        match self {
            Provider::ClaudeCode => ["mcp", "add-json", "--scope", "user", name]
                .into_iter()
                .map(str::to_string)
                .chain([server.to_string()])
                .collect(),
        }
    }

    /// The arguments that uninstall the MCP server `name`.
    pub fn mcp_remove_args(self, name: &str) -> Vec<String> {
        match self {
            Provider::ClaudeCode => ["mcp", "remove", "--scope", "user", name]
                .into_iter()
                .map(str::to_string)
                .collect(),
        }
    }

    fn version_args(self) -> &'static [&'static str] {
        match self {
            Provider::ClaudeCode => &["--version"],
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A version, as three numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub [u64; 3]);

impl Version {
    /// The first `1.2.3` in `text`: what `--version` prints has a name
    /// around it.
    pub fn find(text: &str) -> Option<Self> {
        text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .find_map(|word| {
                let mut parts = word.split('.').map(str::parse::<u64>);
                let version = [
                    parts.next()?.ok()?,
                    parts.next()?.ok()?,
                    parts.next()?.ok()?,
                ];
                Some(Version(version))
            })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HarnessError {
    #[error("could not run `{bin}`: {error}")]
    Run { bin: String, error: io::Error },
    #[error("`{bin} --version` did not say a version: {said}")]
    NoVersion { bin: String, said: String },
    #[error("`{bin}` is {provider} {found}; nit needs {needed} or newer")]
    TooOld {
        bin: String,
        provider: Provider,
        found: Version,
        needed: Version,
    },
}

/// One install of a provider on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Harness {
    pub(crate) provider: Provider,
    pub(crate) bin: String,
    pub(crate) config_dir: Option<PathBuf>,
}

impl Harness {
    /// A provider as it is with nothing said: its own program, the
    /// user's own config.
    pub fn of(provider: Provider) -> Self {
        Self {
            provider,
            bin: provider.bin().to_string(),
            config_dir: None,
        }
    }

    pub fn provider(&self) -> Provider {
        self.provider
    }

    /// The program: a name on the PATH, or a path.
    pub fn bin(&self) -> &str {
        &self.bin
    }

    /// Its config directory, with `~` resolved; `None` for the user's
    /// own.
    pub fn config_dir(&self) -> Option<&Path> {
        self.config_dir.as_deref()
    }

    /// The version that is installed. Runs the program.
    pub fn installed(&self) -> Result<Version, HarnessError> {
        let output = Command::new(&self.bin)
            .args(self.provider.version_args())
            .output()
            .map_err(|error| HarnessError::Run {
                bin: self.bin.clone(),
                error,
            })?;
        let said = String::from_utf8_lossy(&output.stdout);
        Version::find(&said).ok_or_else(|| HarnessError::NoVersion {
            bin: self.bin.clone(),
            said: said.trim().to_string(),
        })
    }

    /// The installed version, if nit can work with it.
    pub fn check(&self) -> Result<Version, HarnessError> {
        let found = self.installed()?;
        let needed = self.provider.min_version();
        if found < needed {
            return Err(HarnessError::TooOld {
                bin: self.bin.clone(),
                provider: self.provider,
                found,
                needed,
            });
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_found_in_what_a_program_says_and_compared_by_number() {
        assert_eq!(
            Version::find("2.1.331 (Claude Code)"),
            Some(Version([2, 1, 331]))
        );
        assert_eq!(
            Version::find("codex-cli 0.9.12\n"),
            Some(Version([0, 9, 12]))
        );
        assert_eq!(Version::find("no numbers here"), None);
        assert_eq!(Version::find("v2.1"), None);
        assert!(Version([2, 0, 10]) > Version([2, 0, 9]));
        assert!(Version([1, 99, 99]) < Version([2, 0, 0]));
    }

    #[test]
    fn a_program_that_isn_t_there_is_said_by_name() {
        let mut harness = Harness::of(Provider::ClaudeCode);
        harness.bin = "/no/such/claude".to_string();
        let error = harness.check().unwrap_err().to_string();
        assert!(error.contains("could not run `/no/such/claude`"), "{error}");
    }
}
