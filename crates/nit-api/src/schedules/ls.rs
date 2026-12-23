//! `schedule_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ScheduleInfo;
use crate::Method;

pub const NAME: &str = "schedule_ls";

/// The schedules of a profile, the config's and the made ones.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleLs {
    /// The profile. Left out: every profile's, or for a standing worker
    /// its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

impl Method for ScheduleLs {
    const NAME: &'static str = NAME;
    type Output = ScheduleLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleLsOutput {
    pub schedules: Vec<ScheduleInfo>,
}
