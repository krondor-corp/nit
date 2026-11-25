//! `thread_get` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ThreadInfo;
use crate::Method;

pub const NAME: &str = "thread_get";

/// Read a thread: what it is about, the code it quotes, and everything said in it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadGet {
    /// The thread's id.
    pub thread: String,
}

impl Method for ThreadGet {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
