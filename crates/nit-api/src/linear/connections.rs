//! `linear_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ConnectionInfo;
use crate::Method;

pub const NAME: &str = "linear_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct LinearLs {}

impl Method for LinearLs {
    const NAME: &'static str = NAME;
    type Output = LinearLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LinearLsOutput {
    /// By name.
    pub connections: Vec<ConnectionInfo>,
}
