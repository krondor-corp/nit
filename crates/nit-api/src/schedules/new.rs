//! `schedule_new` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ScheduleInfo;
use crate::Method;

pub const NAME: &str = "schedule_new";

/// Have nit say `prompt` to a profile's standing worker at a set time:
/// again and again (`cron`), or once (`at` or `in_minutes`). Exactly one
/// of the three.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleNew {
    /// The profile whose standing worker is told. A standing worker
    /// leaves it out: it schedules itself, and nobody else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// What to call it, among the profile's schedules: letters, digits,
    /// `-` and `_`.
    pub name: String,
    /// Five cron fields (minute hour day-of-month month day-of-week), on
    /// the clock of the daemon's machine: `0 9 * * 1-5` is nine every
    /// weekday morning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron: Option<String>,
    /// Once, at this time (RFC 3339, with its offset:
    /// `2026-12-24T09:00:00-05:00`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// Once, this many minutes from now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_minutes: Option<u32>,
    /// What nit says to the standing worker then. It is read with
    /// nothing else of now in mind: write all it will need.
    pub prompt: String,
}

impl Method for ScheduleNew {
    const NAME: &'static str = NAME;
    type Output = ScheduleInfo;
}
