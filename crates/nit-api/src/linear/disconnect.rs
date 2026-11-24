//! `linear_disconnect` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "linear_disconnect";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct LinearDisconnect {
    pub name: String,
}

impl Method for LinearDisconnect {
    const NAME: &'static str = NAME;
    type Output = LinearDisconnectOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LinearDisconnectOutput {
    pub name: String,
}
