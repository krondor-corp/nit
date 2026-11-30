//! `repo_prune` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "repo_prune";

/// Let go of the snapshots of a repo's workers that are gone: their
/// threads keep the text they quote, but no longer what changed by each
/// message.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct RepoPrune {
    /// A registered repo's name.
    pub repo: String,
    /// Say what would go, and change nothing.
    #[serde(default)]
    pub dry_run: bool,
}

impl Method for RepoPrune {
    const NAME: &'static str = NAME;
    type Output = RepoPruneOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RepoPruneOutput {
    pub repo: String,
    /// The removed workers whose snapshots go (or would).
    pub workers: usize,
    /// How many snapshots that is.
    pub snapshots: usize,
    /// What the workers still here keep.
    pub kept: usize,
    pub dry_run: bool,
}
