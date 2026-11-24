//! `briefing_reset` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::BriefingInfo;
use crate::Method;

pub const NAME: &str = "briefing_reset";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct BriefingReset {}

impl Method for BriefingReset {
    const NAME: &'static str = NAME;
    type Output = BriefingInfo;
}
