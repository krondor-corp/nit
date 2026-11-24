//! `key_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::KeyInfo;
use crate::Method;

pub const NAME: &str = "key_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct KeyLs {}

impl Method for KeyLs {
    const NAME: &'static str = NAME;
    type Output = KeyLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeyLsOutput {
    /// Oldest first, revoked ones included.
    pub keys: Vec<KeyInfo>,
}
