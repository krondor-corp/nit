//! Harnesses: the agent command lines nit knows how to drive.
//!
//! A [`Provider`] is what nit knows about one such program: what it is
//! called, how old a version it can work with, how it is told its model
//! and where its config is. A [`Harness`] is one install of a provider
//! on this machine: the program, and a pointer to its config.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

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
    /// What the provider is called in `agents.toml`.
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
    #[error("could not run `{bin}`: {source}")]
    Run {
        bin: String,
        #[source]
        source: io::Error,
    },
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
    /// account's own config.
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

    /// Its config directory, with `~` resolved; `None` for the account's
    /// own.
    pub fn config_dir(&self) -> Option<&Path> {
        self.config_dir.as_deref()
    }

    /// The version that is installed. Runs the program.
    pub fn installed(&self) -> Result<Version, HarnessError> {
        let output = Command::new(&self.bin)
            .args(self.provider.version_args())
            .output()
            .map_err(|source| HarnessError::Run {
                bin: self.bin.clone(),
                source,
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
