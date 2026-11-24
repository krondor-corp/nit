//! [`Agent`] — a harness and a model: what a worker's session runs.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::names::HarnessName;

/// A harness and a model: what a worker's session runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub(super) harness: HarnessName,
    #[serde(default)]
    pub(super) model: Option<String>,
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
