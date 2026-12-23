//! Schedule procedures: what nit says to a profile's standing worker at
//! set times, made, listed and removed while nit runs.

pub mod ls;
pub mod new;
pub mod rm;

use std::fs;

use chrono::{DateTime, SecondsFormat, Utc};

use nit_api::schedules::{ScheduleFrom, ScheduleInfo};
use nit_core::config::{Prompt, Schedule};
use nit_core::names::ProfileName;

use crate::schedules::Made;
use crate::server::procedures::{Caller, Ctx, ProcedureError};
use crate::worktrees::Worktree;

/// The profile a call is about. A standing worker's is its own, and it
/// may name no other; a worker that is not one has no schedules. You
/// name it, or leave it out where `named` may be none.
async fn profile_of(
    named: Option<&str>,
    ctx: &Ctx<'_>,
) -> Result<Option<ProfileName>, ProcedureError> {
    let named = named.map(ProfileName::parse).transpose()?;
    let worker = match ctx.caller {
        Caller::Person => return Ok(named),
        Caller::Agent(Some(worker)) => Worktree::find_by_id(worker, &ctx.state.db).await?,
        Caller::Agent(None) => None,
    };
    let own = worker.as_ref().and_then(Worktree::standing_for).cloned();
    match (own, named) {
        (None, _) => Err(ProcedureError::Failed(
            "only a profile's standing worker has schedules: a worker on a task has none"
                .to_string(),
        )),
        (Some(own), Some(named)) if own != named => Err(ProcedureError::Failed(format!(
            "you are the standing worker of `{own}`: its schedules are the ones you may see \
             and change, not `{named}`'s"
        ))),
        (Some(own), _) => Ok(Some(own)),
    }
}

/// A made schedule, as the wire has it.
fn made(schedule: &Made) -> ScheduleInfo {
    ScheduleInfo {
        profile: schedule.profile().to_string(),
        name: schedule.name().to_string(),
        cron: schedule.cron().map(str::to_string),
        at: schedule.at().map(at),
        prompt: Some(schedule.prompt().to_string()),
        from: ScheduleFrom::Made,
    }
}

/// One the config declares, as the wire has it.
fn declared(profile: &ProfileName, schedule: &Schedule) -> ScheduleInfo {
    ScheduleInfo {
        profile: profile.to_string(),
        name: schedule.name().to_string(),
        cron: Some(schedule.cron().to_string()),
        at: None,
        prompt: match schedule.prompt() {
            Prompt::Text(text) => Some(text.clone()),
            Prompt::File(file) => fs::read_to_string(file).ok(),
        },
        from: ScheduleFrom::Config,
    }
}

fn at(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}
