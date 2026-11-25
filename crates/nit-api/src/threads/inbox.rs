//! `inbox` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::worktrees::WorktreeInfo;
use crate::Method;

pub const NAME: &str = "inbox";

/// What is waiting on you: threads with something you have not seen (answers, escalations, things the agent ignored), and workers whose session stopped.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct Inbox {}

impl Method for Inbox {
    const NAME: &'static str = NAME;
    type Output = InboxOutput;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxOutput {
    pub threads: Vec<ThreadInfo>,
    /// Workers whose session ended or failed.
    pub stopped: Vec<WorktreeInfo>,
}
