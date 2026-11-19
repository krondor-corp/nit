//! `whoami` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "whoami";

/// Which key this is, and where it acts — no input.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct WhoAmI {}

impl Method for WhoAmI {
    const NAME: &'static str = NAME;
    type Output = WhoAmIOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WhoAmIOutput {
    /// The slug of the workspace this key acts in.
    pub workspace: String,
    /// What a person calls that workspace.
    pub workspace_name: String,
    /// The key's name: what it was made for.
    pub api_key: String,
    /// The start of the key's token, as `nit-server key ls` shows it.
    pub key_prefix: String,
}
