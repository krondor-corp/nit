//! `thread_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::Method;

pub const NAME: &str = "thread_ls";

/// List threads, newest first: your own worker's (from the agent), or, from a
/// person, a worker's, a repo's or every one.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ThreadLs {
    /// A person's only: the repo whose threads to list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// A person's only: with `repo`, the worker whose threads to list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

impl Method for ThreadLs {
    const NAME: &'static str = NAME;
    type Output = ThreadLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadLsOutput {
    pub threads: Vec<ThreadInfo>,
}
