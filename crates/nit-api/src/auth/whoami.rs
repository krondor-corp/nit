//! `whoami` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "whoami";

/// Who the server takes this caller to be — no input.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct WhoAmI {}

impl Method for WhoAmI {
    const NAME: &'static str = NAME;
    type Output = WhoAmIOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WhoAmIOutput {
    /// `owner` for the account nit runs as, reaching it on its own
    /// machine; `key` for a caller holding an API key.
    pub caller: String,
    /// The key's name: what it was made for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// The start of the key's token, as `nit key ls` shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_prefix: Option<String>,
}
