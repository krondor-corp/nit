//! Harnesses: the agent command lines nit knows how to drive.
//!
//! A [`Provider`] is what nit knows about one such program: what it is
//! called, how old a version it can work with, how it is told its model
//! and where its config is. A [`Harness`] is one install of a provider
//! on this machine: the program, and a pointer to its config.

use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::agent::{Effort, Permissions};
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

/// A command line nit knows: Claude Code, and Google's Antigravity CLI.
///
/// NOTE(canonical): everything nit knows about a harness's command line
/// is a method here. Adding a harness is adding a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    ClaudeCode,
    Antigravity,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a provider: there is `claude-code` and `antigravity`")]
pub struct ProviderError(String);

impl FromStr for Provider {
    type Err = ProviderError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        [Provider::ClaudeCode, Provider::Antigravity]
            .into_iter()
            .find(|provider| provider.name() == raw)
            .ok_or_else(|| ProviderError(raw.to_string()))
    }
}

impl Provider {
    /// What the provider is called in `config.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Provider::ClaudeCode => "claude-code",
            Provider::Antigravity => "antigravity",
        }
    }

    /// What the provider is called, to a person.
    pub fn title(self) -> &'static str {
        match self {
            Provider::ClaudeCode => "Claude Code",
            Provider::Antigravity => "Antigravity",
        }
    }

    /// The program, as it is found on the PATH.
    pub fn bin(self) -> &'static str {
        match self {
            Provider::ClaudeCode => "claude",
            Provider::Antigravity => "agy",
        }
    }

    /// The oldest version nit works with: the hooks it installs, and the
    /// arguments it starts a session with, are all there from this one.
    pub fn min_version(self) -> Version {
        match self {
            Provider::ClaudeCode => Version([2, 0, 0]),
            Provider::Antigravity => Version([1, 5, 27]),
        }
    }

    /// The variable the program reads its config directory from.
    /// Antigravity has none: its config is under `~/.gemini`, and there
    /// is one of it for the account.
    pub fn config_env(self) -> Option<&'static str> {
        match self {
            Provider::ClaudeCode => Some("CLAUDE_CONFIG_DIR"),
            Provider::Antigravity => None,
        }
    }

    /// The variable the program reads its API key from, when nit runs it
    /// by key. Claude Code runs as the login in its config directory.
    /// Antigravity runs on the Gemini API, by key, and no other way:
    /// that is the one way to its models nit speaks.
    pub fn key_env(self) -> Option<&'static str> {
        match self {
            Provider::ClaudeCode => None,
            Provider::Antigravity => Some("GEMINI_API_KEY"),
        }
    }

    /// The arguments for how hard the model thinks.
    pub fn effort_args(self, effort: Effort) -> Vec<String> {
        match self {
            Provider::ClaudeCode | Provider::Antigravity => {
                vec!["--effort".to_string(), effort.as_str().to_string()]
            }
        }
    }

    /// The arguments for what the agent may do without asking; with
    /// nothing said, the harness's own way for Claude Code, and `all`
    /// for Antigravity. `None` when the harness can't be run so:
    /// Antigravity has no hook that says it is waiting on a person, so
    /// its workers may not be ones that ask; and since even its auto
    /// mode stops on what it judges unsafe, unheard, a worker that says
    /// nothing is one nothing stops.
    pub fn permission_args(self, permissions: Option<Permissions>) -> Option<Vec<String>> {
        let args: &[&str] = match (self, permissions) {
            (Provider::ClaudeCode, None) => &[],
            (Provider::ClaudeCode, Some(Permissions::Ask)) => &["--permission-mode", "manual"],
            (Provider::ClaudeCode, Some(Permissions::Edits)) => {
                &["--permission-mode", "acceptEdits"]
            }
            (Provider::ClaudeCode, Some(Permissions::Auto)) => &["--permission-mode", "auto"],
            (Provider::ClaudeCode, Some(Permissions::All)) => {
                &["--permission-mode", "bypassPermissions"]
            }
            (Provider::Antigravity, Some(Permissions::Auto)) => &["--mode", "auto"],
            (Provider::Antigravity, None | Some(Permissions::All)) => {
                &["--dangerously-skip-permissions"]
            }
            (Provider::Antigravity, Some(Permissions::Ask | Permissions::Edits)) => return None,
        };
        Some(args.iter().map(|arg| arg.to_string()).collect())
    }

    /// The arguments that pick `model`.
    pub fn model_args(self, model: &str) -> Vec<String> {
        match self {
            Provider::ClaudeCode | Provider::Antigravity => {
                vec!["--model".to_string(), model.to_string()]
            }
        }
    }

    /// The `sh` words that add the text of `file` to the session's
    /// system prompt. The file is read when the session starts. `None`
    /// for a harness with no such argument: its hook is given the prompt
    /// as the session starts ([`Provider::prompt_answer`]).
    pub fn system_prompt_words(self, file: &Path) -> Option<String> {
        let file = file.to_string_lossy().replace('\'', r"'\''");
        match self {
            Provider::ClaudeCode => Some(format!("--append-system-prompt \"$(cat '{file}')\"")),
            Provider::Antigravity => None,
        }
    }

    /// The `sh` words every worker's session has, in the worktree `cwd`:
    /// what lets its agent work there with nobody watching. For
    /// Antigravity: the worktree trusted and nit's tools allowed, and the
    /// Gemini API as where its models are, whatever the account's own
    /// settings say; for this session only. `agy` takes only its last
    /// `--settings`, and this is after an agent's own arguments.
    pub fn worker_words(self, cwd: &Path) -> Option<String> {
        match self {
            Provider::ClaudeCode => None,
            Provider::Antigravity => {
                let settings = json!({
                    "modelProvider": "gemini",
                    "trustedWorkspaces": [cwd.to_string_lossy()],
                    "permissions": { "allow": [format!("mcp({MCP_SERVER}/*)")] },
                });
                Some(format!("--settings {}", sh::quote(&settings.to_string())))
            }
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
            // As `agy mcp add` writes it.
            Provider::Antigravity => json!({
                "command": NIT,
                "args": ["mcp", "serve"],
                "disabled": false,
            }),
        }
    }

    /// The `sh` words that run a worker's agent in its session: a new
    /// one under the id nit gave it, or the one it had, resumed. A new
    /// Antigravity session has no words: it is given its id by the
    /// harness, which its hooks then say ([`Provider::session_of`]).
    pub fn session_words(self, session: &Session) -> Option<String> {
        match (self, session) {
            (Provider::ClaudeCode, Session::New(id)) => {
                Some(format!("--session-id {}", sh::quote(id)))
            }
            (Provider::ClaudeCode, Session::Resume(id)) => {
                Some(format!("--resume {}", sh::quote(id)))
            }
            (Provider::Antigravity, Session::New(_)) => None,
            (Provider::Antigravity, Session::Resume(id)) => {
                Some(format!("--conversation {}", sh::quote(id)))
            }
        }
    }

    /// Whether the harness gives a session its id, where nit can't:
    /// its hooks then say which session they ran in.
    pub fn names_sessions(self) -> bool {
        match self {
            Provider::ClaudeCode => false,
            Provider::Antigravity => true,
        }
    }

    /// The session a hook was run in, from what the harness gave the
    /// hook to read; `None` for a harness whose sessions have the ids nit
    /// gave them.
    pub fn session_of(self, input: &Value) -> Option<&str> {
        match self {
            Provider::ClaudeCode => None,
            Provider::Antigravity => input["conversationId"].as_str(),
        }
    }

    /// The `sh` words that give the agent its first prompt, last on its
    /// command line. Claude Code's `--mcp-config` takes every value that
    /// follows it, so the prompt comes after `--`, which ends the flags.
    /// Antigravity's `-i` runs the prompt and stays in the session.
    pub fn prompt_words(self, prompt: &str) -> String {
        match self {
            Provider::ClaudeCode => format!("-- {}", sh::quote(prompt)),
            Provider::Antigravity => format!("-i {}", sh::quote(prompt)),
        }
    }

    /// The `sh` words that give one session nit's MCP server, whatever
    /// its harness has installed. `None` for a harness that takes its
    /// servers only from its config: a worker has nit's tools there only
    /// if nit's server is installed.
    pub fn mcp_words(self) -> Option<String> {
        match self {
            Provider::ClaudeCode => {
                let config = json!({ "mcpServers": { MCP_SERVER: self.mcp_server() } });
                Some(format!("--mcp-config {}", sh::quote(&config.to_string())))
            }
            Provider::Antigravity => None,
        }
    }

    /// What a hook prints to keep a stopping agent going, for `reason`.
    pub fn hold_answer(self, reason: &str) -> Value {
        match self {
            Provider::ClaudeCode => json!({ "decision": "block", "reason": reason }),
            Provider::Antigravity => json!({ "decision": "continue", "reason": reason }),
        }
    }

    /// What a hook prints as a session starts, to add `prompt` to its
    /// system prompt; `None` for a harness told on its command line.
    pub fn prompt_answer(self, prompt: &str) -> Option<Value> {
        match self {
            Provider::ClaudeCode => None,
            Provider::Antigravity => Some(json!({
                "injectSteps": [{ "systemMessage": { "systemMessage": prompt } }],
            })),
        }
    }

    /// What a hook prints when it has nothing to say: Claude Code takes
    /// silence, Antigravity an empty answer.
    pub fn quiet_answer(self) -> Option<Value> {
        match self {
            Provider::ClaudeCode => None,
            Provider::Antigravity => Some(json!({})),
        }
    }

    /// The file the harness lists its installed MCP servers in, for a
    /// config directory (`None`: the user's own).
    pub fn mcp_file(self, config_dir: Option<&Path>) -> Option<PathBuf> {
        match self {
            Provider::ClaudeCode => match config_dir {
                Some(dir) => Some(dir.join(".claude.json")),
                None => match env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
                    Some(dir) => Some(PathBuf::from(dir).join(".claude.json")),
                    None => env::var_os("HOME")
                        .filter(|v| !v.is_empty())
                        .map(|home| PathBuf::from(home).join(".claude.json")),
                },
            },
            Provider::Antigravity => gemini_config().map(|dir| dir.join("mcp_config.json")),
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
            // `agy mcp add <name> <command> [args...]`, for every session:
            // it has no other scope.
            Provider::Antigravity => ["mcp", "add", name]
                .into_iter()
                .chain(server["command"].as_str())
                .chain(
                    server["args"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str),
                )
                .map(str::to_string)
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
            Provider::Antigravity => ["mcp", "remove", name]
                .into_iter()
                .map(str::to_string)
                .collect(),
        }
    }

    fn version_args(self) -> &'static [&'static str] {
        match self {
            Provider::ClaudeCode | Provider::Antigravity => &["--version"],
        }
    }
}

/// Where Antigravity keeps the hooks and MCP servers of every session:
/// `~/.gemini/config`.
pub(super) fn gemini_config() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".gemini").join("config"))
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
    #[error(
        "{provider} runs by API key and nit has none for it: set `key_file` on its harness \
         in the config (`nit config edit`), or {variable} for the daemon"
    )]
    NoKey {
        provider: &'static str,
        variable: &'static str,
    },
    #[error("{path}: {error}")]
    KeyFile { path: PathBuf, error: io::Error },
    #[error("{path} is empty: it is to hold the API key")]
    EmptyKeyFile { path: PathBuf },
}

/// One install of a provider on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Harness {
    pub(crate) provider: Provider,
    pub(crate) bin: String,
    pub(crate) config_dir: Option<PathBuf>,
    pub(crate) key_file: Option<PathBuf>,
}

impl Harness {
    /// A provider as it is with nothing said: its own program, the
    /// user's own config.
    pub fn of(provider: Provider) -> Self {
        Self {
            provider,
            bin: provider.bin().to_string(),
            config_dir: None,
            key_file: None,
        }
    }

    /// A harness as it was recorded: a provider, its program, its config
    /// directory (`None` for the user's own), and the file its API key
    /// is in.
    pub fn new(
        provider: Provider,
        bin: String,
        config_dir: Option<PathBuf>,
        key_file: Option<PathBuf>,
    ) -> Self {
        Self {
            provider,
            bin,
            config_dir,
            key_file,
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

    /// The file its API key is in, with `~` resolved.
    pub fn key_file(&self) -> Option<&Path> {
        self.key_file.as_deref()
    }

    /// What a session of it is given to run by: the variable its
    /// provider reads its API key from, and the key, read now from the
    /// harness's file, else the daemon's own environment. `None` for a
    /// provider that runs as a login.
    pub fn key(&self) -> Result<Option<(&'static str, String)>, HarnessError> {
        let Some(variable) = self.provider.key_env() else {
            return Ok(None);
        };
        let key = match &self.key_file {
            Some(path) => {
                let text = fs::read_to_string(path).map_err(|error| HarnessError::KeyFile {
                    path: path.clone(),
                    error,
                })?;
                let key = text.trim().to_string();
                if key.is_empty() {
                    return Err(HarnessError::EmptyKeyFile { path: path.clone() });
                }
                key
            }
            None => env::var(variable)
                .ok()
                .filter(|key| !key.trim().is_empty())
                .ok_or(HarnessError::NoKey {
                    provider: self.provider.title(),
                    variable,
                })?,
        };
        Ok(Some((variable, key)))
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
    fn a_provider_is_read_by_the_name_the_config_gives_it() {
        assert_eq!("claude-code".parse(), Ok(Provider::ClaudeCode));
        assert_eq!("antigravity".parse(), Ok(Provider::Antigravity));
        let error = "emacs".parse::<Provider>().unwrap_err().to_string();
        assert!(error.contains("`emacs` is not a provider"), "{error}");
    }

    #[test]
    fn an_antigravity_worker_runs_unattended_and_is_resumed_by_the_id_its_hooks_said() {
        let agy = Provider::Antigravity;
        assert_eq!(agy.session_words(&Session::New("minted".into())), None);
        assert_eq!(
            agy.session_words(&Session::Resume("c1".into())).as_deref(),
            Some("--conversation 'c1'")
        );
        assert_eq!(
            agy.session_of(&json!({ "conversationId": "c1", "hookEventName": "Stop" })),
            Some("c1")
        );
        assert_eq!(
            agy.worker_words(Path::new("/repo/.nit/fix")).as_deref(),
            Some(
                "--settings '{\"modelProvider\":\"gemini\",\
                 \"trustedWorkspaces\":[\"/repo/.nit/fix\"],\
                 \"permissions\":{\"allow\":[\"mcp(nit/*)\"]}}'"
            )
        );
        assert_eq!(agy.prompt_words("fix it"), "-i 'fix it'");
        assert_eq!(agy.mcp_words(), None);
        assert_eq!(agy.system_prompt_words(Path::new("/p.md")), None);
    }

    #[test]
    fn what_an_agent_may_do_is_said_once_and_each_harness_is_told_in_its_own_words() {
        let claude = |p| Provider::ClaudeCode.permission_args(p).unwrap().join(" ");
        assert_eq!(claude(None), "");
        assert_eq!(claude(Some(Permissions::Ask)), "--permission-mode manual");
        assert_eq!(
            claude(Some(Permissions::Edits)),
            "--permission-mode acceptEdits"
        );
        assert_eq!(
            claude(Some(Permissions::All)),
            "--permission-mode bypassPermissions"
        );

        // Antigravity can't say it is waiting, so it never is.
        let agy = |p| Provider::Antigravity.permission_args(p);
        assert_eq!(agy(None).unwrap(), ["--dangerously-skip-permissions"]);
        assert_eq!(agy(Some(Permissions::Auto)).unwrap(), ["--mode", "auto"]);
        assert_eq!(
            agy(Some(Permissions::All)).unwrap(),
            ["--dangerously-skip-permissions"]
        );
        assert_eq!(agy(Some(Permissions::Ask)), None);
        assert_eq!(agy(Some(Permissions::Edits)), None);

        assert_eq!(
            Provider::Antigravity.effort_args(Effort::Xhigh),
            ["--effort", "xhigh"]
        );
    }

    #[test]
    fn a_harness_run_by_key_reads_it_from_its_file_each_time() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("gemini-key");
        let mut harness = Harness::of(Provider::Antigravity);
        harness.key_file = Some(file.clone());

        let missing = harness.key().unwrap_err().to_string();
        assert!(missing.contains("gemini-key"), "{missing}");
        fs::write(&file, "\n").unwrap();
        let empty = harness.key().unwrap_err().to_string();
        assert!(empty.contains("is empty"), "{empty}");
        fs::write(&file, "k-123\n").unwrap();
        assert_eq!(
            harness.key().unwrap(),
            Some(("GEMINI_API_KEY", "k-123".to_string()))
        );

        // Claude Code runs as its login: there is no key to give it.
        assert_eq!(Harness::of(Provider::ClaudeCode).key().unwrap(), None);
    }

    #[test]
    fn each_harness_is_answered_in_its_own_words() {
        assert_eq!(
            Provider::ClaudeCode.hold_answer("answer the thread"),
            json!({ "decision": "block", "reason": "answer the thread" })
        );
        assert_eq!(
            Provider::Antigravity.hold_answer("answer the thread"),
            json!({ "decision": "continue", "reason": "answer the thread" })
        );
        assert_eq!(Provider::ClaudeCode.prompt_answer("be kind"), None);
        assert_eq!(
            Provider::Antigravity.prompt_answer("be kind"),
            Some(json!({ "injectSteps": [{ "systemMessage": { "systemMessage": "be kind" } }] }))
        );
        assert_eq!(Provider::ClaudeCode.quiet_answer(), None);
        assert_eq!(Provider::Antigravity.quiet_answer(), Some(json!({})));
    }

    #[test]
    fn antigravity_installs_nit_s_server_by_its_command_and_arguments() {
        let agy = Provider::Antigravity;
        assert_eq!(
            agy.mcp_add_args("nit", &agy.mcp_server()),
            ["mcp", "add", "nit", "nit", "mcp", "serve"]
        );
        assert_eq!(agy.mcp_remove_args("nit"), ["mcp", "remove", "nit"]);
    }

    #[test]
    fn a_program_that_isn_t_there_is_said_by_name() {
        let mut harness = Harness::of(Provider::ClaudeCode);
        harness.bin = "/no/such/claude".to_string();
        let error = harness.check().unwrap_err().to_string();
        assert!(error.contains("could not run `/no/such/claude`"), "{error}");
    }
}
