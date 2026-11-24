//! System prompt wire contracts: what nit tells every worker's agent before
//! its task, read and changed.

pub mod get;
pub mod reset;
pub mod set;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use get::PromptGet;
pub use reset::PromptReset;
pub use set::PromptSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PromptInfo {
    /// The template. `{repo}`, `{branch}`, `{worktree}` and `{issue}` are
    /// filled in for each worker.
    pub text: String,
    /// Whether this is the one nit ships, not one the account wrote.
    pub shipped: bool,
    /// Where the account's own is kept, on the daemon's machine.
    pub path: String,
    /// Names the text. Give it back to prompt_set, and a change made
    /// in the meantime is refused, not overwritten.
    pub revision: String,
}
