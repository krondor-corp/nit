//! `linear_connect` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ConnectionInfo;
use crate::Method;

pub const NAME: &str = "linear_connect";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct LinearConnect {
    /// What to call the connection: lowercase letters, digits and dashes.
    pub name: String,
    /// A Linear API key (Linear > Settings > API).
    pub api_key: String,
}

impl Method for LinearConnect {
    const NAME: &'static str = NAME;
    type Output = ConnectionInfo;
}
