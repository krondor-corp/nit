//! [`Agent`] — a harness and a model: what a worker's session runs.
//!
//! [`Effort`] and [`Permissions`] are nit's own words for what every
//! harness has under a name of its own: an agent says them once, and its
//! harness's provider turns them into its arguments.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::names::HarnessName;

/// How hard an agent's model thinks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Xhigh => "xhigh",
            Effort::Max => "max",
        }
    }
}

/// What an agent may do without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permissions {
    /// Nothing that changes anything: it asks first.
    Ask,
    /// Edit files; it asks before anything else.
    Edits,
    /// Whatever its harness judges safe.
    Auto,
    /// Everything.
    All,
}

impl Permissions {
    pub fn as_str(self) -> &'static str {
        match self {
            Permissions::Ask => "ask",
            Permissions::Edits => "edits",
            Permissions::Auto => "auto",
            Permissions::All => "all",
        }
    }
}

/// A harness and a model: what a worker's session runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub(super) harness: HarnessName,
    #[serde(default)]
    pub(super) model: Option<String>,
    #[serde(default)]
    pub(super) effort: Option<Effort>,
    #[serde(default)]
    pub(super) permissions: Option<Permissions>,
    #[serde(default)]
    pub(super) args: Vec<String>,
    #[serde(default)]
    pub(super) env: BTreeMap<String, String>,
}

impl Agent {
    /// The name of the harness it runs in.
    pub fn harness(&self) -> &HarnessName {
        &self.harness
    }

    /// Its model; `None` for whatever the harness uses by itself.
    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }
}
