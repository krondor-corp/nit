//! `key_revoke` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::KeyInfo;
use crate::Method;

pub const NAME: &str = "key_revoke";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct KeyRevoke {
    /// The start of the key's token, as key_ls shows it: enough of it to
    /// pick out one live key.
    pub prefix: String,
}

impl Method for KeyRevoke {
    const NAME: &'static str = NAME;
    type Output = KeyInfo;
}
