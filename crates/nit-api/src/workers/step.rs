//! [`Step`] — one thing a worker's agent did, as its hooks report it (or
//! its transcript says it) and the daemon keeps it: a prompt, a tool
//! call, what it said, a stop.

use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What kind of thing an agent did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// It was given a prompt.
    Prompt,
    /// It called a tool.
    Tool,
    /// It said something: its text, read from its transcript (no hook
    /// carries it).
    Said,
    /// It finished its turn.
    Stopped,
    /// It stopped on something only a person can answer.
    Waiting,
    /// Its conversation was compacted.
    Compacted,
}

/// How a tool call stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Running,
    Ok,
    Failed,
}

/// One thing an agent did: what its hook reports. The daemon says when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Step {
    pub kind: StepKind,
    /// The tool called, as the harness names it: `Bash`, `Edit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// One line that says what it was about, for showing: a command's
    /// first line, a path in the worktree, a pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// For a tool call: running until it ends, then ok or failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<StepStatus>,
    /// A prompt, or what the agent said, whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A tool call's whole input, as the harness gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Value>,
    /// A tool call's whole result, as the harness gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
    /// The harness's session it happened in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The harness's id for a tool call: its end is matched to its start
    /// by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
}

/// A step as the daemon keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepInfo {
    /// Its place among every step nit has kept: later steps have higher.
    pub seq: i64,
    /// RFC 3339: when it was reported.
    pub at: String,
    /// RFC 3339: when a tool call ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(flatten)]
    pub step: Step,
    /// Set when `input` was cut: its whole size, in bytes of JSON.
    /// `input` is then the start of that JSON, as a string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_size: Option<u64>,
    /// Set when `output` was cut, as `input_size`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepParseError(String);

impl fmt::Display for StepParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a step's kind or status", self.0)
    }
}

impl std::error::Error for StepParseError {}

impl StepKind {
    /// The word it is on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            StepKind::Prompt => "prompt",
            StepKind::Tool => "tool",
            StepKind::Said => "said",
            StepKind::Stopped => "stopped",
            StepKind::Waiting => "waiting",
            StepKind::Compacted => "compacted",
        }
    }
}

impl FromStr for StepKind {
    type Err = StepParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "prompt" => Ok(StepKind::Prompt),
            "tool" => Ok(StepKind::Tool),
            "said" => Ok(StepKind::Said),
            "stopped" => Ok(StepKind::Stopped),
            "waiting" => Ok(StepKind::Waiting),
            "compacted" => Ok(StepKind::Compacted),
            other => Err(StepParseError(other.to_string())),
        }
    }
}

impl fmt::Display for StepKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl StepStatus {
    /// The word it is on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            StepStatus::Running => "running",
            StepStatus::Ok => "ok",
            StepStatus::Failed => "failed",
        }
    }
}

impl FromStr for StepStatus {
    type Err = StepParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "running" => Ok(StepStatus::Running),
            "ok" => Ok(StepStatus::Ok),
            "failed" => Ok(StepStatus::Failed),
            other => Err(StepParseError(other.to_string())),
        }
    }
}

impl fmt::Display for StepStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
