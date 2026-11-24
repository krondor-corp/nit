//! `briefing_get` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::BriefingInfo;
use crate::Method;

pub const NAME: &str = "briefing_get";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct BriefingGet {}

impl Method for BriefingGet {
    const NAME: &'static str = NAME;
    type Output = BriefingInfo;
}
