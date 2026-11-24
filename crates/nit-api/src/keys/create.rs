//! `key_create` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::KeyInfo;
use crate::Method;

pub const NAME: &str = "key_create";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct KeyCreate {
    /// What the key is for: a machine, an agent.
    pub name: String,
}

impl Method for KeyCreate {
    const NAME: &'static str = NAME;
    type Output = KeyCreated;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeyCreated {
    /// The whole token. It cannot be read back later.
    pub token: String,
    pub key: KeyInfo,
}
