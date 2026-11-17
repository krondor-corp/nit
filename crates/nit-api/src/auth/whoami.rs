//! `whoami` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "whoami";

/// The authenticated caller's identity — no input.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct WhoAmI {}

impl Method for WhoAmI {
    const NAME: &'static str = NAME;
    type Output = WhoAmIOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WhoAmIOutput {
    pub email: String,
    pub name: String,
    /// Whether the caller administers this server.
    pub is_admin: bool,
    /// How this call was authenticated: `"session"` (a browser cookie) or
    /// `"api_key"`.
    pub via: String,
    /// The API key's name, when the call used one.
    pub api_key: Option<String>,
    /// The slug of the workspace this call acts in.
    pub workspace: String,
    /// Every workspace the caller belongs to.
    pub workspaces: Vec<WorkspaceRef>,
}

/// A workspace the caller belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceRef {
    pub slug: String,
    pub name: String,
    /// `"owner"` or `"member"`.
    pub role: String,
}
