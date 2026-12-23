//! Schedule wire contracts: what nit says to a profile's standing
//! worker at set times.

pub mod ls;
pub mod new;
pub mod rm;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use ls::{ScheduleLs, ScheduleLsOutput};
pub use new::ScheduleNew;
pub use rm::{ScheduleRm, ScheduleRmOutput};

/// Where a schedule is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleFrom {
    /// The config declares it: it is changed there.
    Config,
    /// Made while nit runs, with `schedule_new`: `schedule_rm` removes
    /// it.
    Made,
}

/// One schedule of a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleInfo {
    pub profile: String,
    /// What it is called, among its profile's.
    pub name: String,
    /// When it is said, again and again: five cron fields, on the
    /// clock of the daemon's machine. None for one said once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron: Option<String>,
    /// When it is said, once (RFC 3339): it is gone after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// What is said. None for a config schedule whose prompt is a file
    /// that can't be read now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    pub from: ScheduleFrom,
}
