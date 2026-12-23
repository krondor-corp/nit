//! `schedule_rm` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "schedule_rm";

/// Remove a schedule made with `schedule_new`: it is not said again.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleRm {
    /// The profile it is of. A standing worker leaves it out: it
    /// removes its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    pub name: String,
}

impl Method for ScheduleRm {
    const NAME: &'static str = NAME;
    type Output = ScheduleRmOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleRmOutput {
    pub profile: String,
    pub name: String,
}
