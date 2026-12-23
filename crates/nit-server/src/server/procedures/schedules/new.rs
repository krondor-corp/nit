//! `schedule_new` — have nit say something to a profile's standing
//! worker at a set time.

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;

use nit_api::schedules::ScheduleInfo;
use nit_core::config::Cron;
use nit_core::names::ScheduleName;

use super::{made, profile_of};
use crate::schedules::{Made, When};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::schedules::ScheduleNew;

#[async_trait]
impl Procedure for ScheduleNew {
    fn description() -> &'static str {
        "Has nit say `prompt` to a profile's standing worker at a set time, as a thread of its \
         own: again and again (`cron`: five fields, on the clock of the daemon's machine), or \
         once (`at`, an RFC 3339 time, or `in_minutes` from now), after which it is gone. Give \
         exactly one of the three. For a standing worker to schedule itself: a reminder, \
         something to check later, a routine its person asked for. It is read then with \
         nothing of now in mind, so `prompt` says all it will need. A worker on a task has no \
         schedules."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ScheduleInfo, ProcedureError> {
        let db = &ctx.state.db;
        let invalid = |why: String| ProcedureError::InvalidParams(why);
        let profile = profile_of(self.profile.as_deref(), ctx)
            .await?
            .ok_or_else(|| invalid("profile: say whose standing worker it is for".to_string()))?;
        let name = ScheduleName::parse(&self.name).map_err(|e| invalid(e.to_string()))?;
        if self.prompt.trim().is_empty() {
            return Err(invalid("prompt: there is nothing to say".to_string()));
        }
        let now = Utc::now();
        let when = match (&self.cron, &self.at, self.in_minutes) {
            (Some(cron), None, None) => {
                When::Cron(Cron::parse(cron).map_err(|e| invalid(format!("cron: {e}")))?)
            }
            (None, Some(at), None) => {
                let at = DateTime::parse_from_rfc3339(at)
                    .map_err(|e| invalid(format!("at: `{at}` is not an RFC 3339 time: {e}")))?
                    .with_timezone(&Utc);
                if at <= now {
                    return Err(invalid(format!("at: {at} has passed (it is {now})")));
                }
                When::Once(at)
            }
            (None, None, Some(0)) => {
                return Err(invalid(
                    "in_minutes: 0 is now: say it, or give a time to come".to_string(),
                ))
            }
            (None, None, Some(minutes)) => When::Once(now + Duration::minutes(minutes.into())),
            _ => {
                return Err(invalid(
                    "give exactly one of `cron`, `at` and `in_minutes`".to_string(),
                ))
            }
        };
        // Whoever it is for must be there to be told, and the config's
        // schedules keep their names.
        let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
        let home = config
            .profile(&profile)
            .map_err(ProcedureError::failed)?
            .home()
            .ok_or_else(|| {
                ProcedureError::Failed(format!(
                    "the profile `{profile}` has no `home`, so no standing worker to say it to"
                ))
            })?;
        if home.schedules().iter().any(|s| s.name() == &name) {
            return Err(ProcedureError::Failed(format!(
                "`{profile}` has a schedule `{name}` in the config: call this one something else"
            )));
        }
        let kept = Made::make(&profile, &name, &when, self.prompt.trim(), db).await?;
        let kept = kept.ok_or_else(|| {
            ProcedureError::Failed(format!(
                "`{profile}` has a schedule `{name}` already: remove it with `schedule_rm` \
                 first, or call this one something else"
            ))
        })?;
        Ok(made(&kept))
    }
}
