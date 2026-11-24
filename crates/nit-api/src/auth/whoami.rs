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
    /// `owner` for the account nit runs as; `worker` for a worker's
    /// session, which calls with the token the daemon gave it.
    pub caller: String,
    /// The worker, as `worker:<repo>/<branch>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// The start of its token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_prefix: Option<String>,
}
