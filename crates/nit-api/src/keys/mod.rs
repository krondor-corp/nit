//! Key wire contracts: the API keys callers other than the account use.

pub mod create;
pub mod ls;
pub mod revoke;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use create::{KeyCreate, KeyCreated};
pub use ls::{KeyLs, KeyLsOutput};
pub use revoke::KeyRevoke;

/// A key, without its token: that is shown once, when it is made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeyInfo {
    /// What the key is for: a machine, a worker.
    pub name: String,
    /// The start of its token: what tells keys apart, and what revoking
    /// one takes.
    pub prefix: String,
    /// RFC 3339.
    pub created_at: String,
    /// RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<String>,
    /// RFC 3339. Set once the key no longer works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<String>,
}
