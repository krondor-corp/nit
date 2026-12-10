//! [`AgentRun`] — what a worker's agent was started with: the agent, its
//! harness, and the line that started it, as they were then.
//!
//! A worker is its worktree, this, and its session in the harness. The
//! config is a recipe for starting workers: change it and the workers
//! already started are resumed as they were, since a session exists only
//! in the program and config directory that made it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use nit_core::config::{Harness, Provider};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRun {
    /// The agent's name in the config, then.
    pub agent: String,
    /// Its harness's name in the config, then.
    pub harness: String,
    pub provider: Provider,
    /// Its harness's program, and config directory (`None` for the
    /// user's own).
    pub bin: String,
    pub config_dir: Option<PathBuf>,
    /// The file its harness's API key is in, for one run by key.
    #[serde(default)]
    pub key_file: Option<PathBuf>,
    /// The `sh` words that started it, without its session or prompt: its
    /// variables (the harness's config directory among them), the
    /// program, the model and arguments.
    pub line: String,
    /// The model it was started with, when its agent names one.
    #[serde(default)]
    pub model: Option<String>,
}

impl AgentRun {
    /// Who it is, to a person: `opus in Claude Code`, or the harness alone
    /// when the agent names no model.
    pub fn who(&self) -> String {
        match &self.model {
            Some(model) => format!("{model} in {}", self.provider.title()),
            None => self.provider.title().to_string(),
        }
    }

    /// The harness it runs in, as it was.
    pub fn harness(&self) -> Harness {
        Harness::new(
            self.provider,
            self.bin.clone(),
            self.config_dir.clone(),
            self.key_file.clone(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(model: Option<&str>) -> AgentRun {
        AgentRun {
            agent: "opus".into(),
            harness: "work".into(),
            provider: Provider::ClaudeCode,
            bin: "claude".into(),
            config_dir: None,
            key_file: None,
            line: "claude".into(),
            model: model.map(str::to_string),
        }
    }

    #[test]
    fn a_run_is_named_by_its_model_in_its_harness() {
        assert_eq!(run(Some("opus")).who(), "opus in Claude Code");
        assert_eq!(run(None).who(), "Claude Code");
    }
}
