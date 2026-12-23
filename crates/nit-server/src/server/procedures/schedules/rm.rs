//! `schedule_rm` — remove a schedule made while nit runs.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::schedules::ScheduleRmOutput;
use nit_core::names::ScheduleName;

use super::profile_of;
use crate::schedules::Made;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::schedules::ScheduleRm;

#[async_trait]
impl Procedure for ScheduleRm {
    fn description() -> &'static str {
        "Removes a schedule made with `schedule_new`, so it is not said again. One the config \
         declares is not removed here: it is taken out of the config. A standing worker \
         removes its own."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ScheduleRmOutput, ProcedureError> {
        let invalid = |why: String| ProcedureError::InvalidParams(why);
        let profile = profile_of(self.profile.as_deref(), ctx)
            .await?
            .ok_or_else(|| invalid("profile: say whose schedule it is".to_string()))?;
        let name = ScheduleName::parse(&self.name).map_err(|e| invalid(e.to_string()))?;
        if !Made::rm(&profile, &name, &ctx.state.db).await? {
            let declared = ctx.state.config().await.is_ok_and(|config| {
                config.homes().any(|(p, home)| {
                    p.name() == &profile && home.schedules().iter().any(|s| s.name() == &name)
                })
            });
            return Err(ProcedureError::Failed(match declared {
                true => format!(
                    "`{profile}`'s `{name}` is in the config: it is taken out there, by its \
                     person"
                ),
                false => format!("`{profile}` has no schedule `{name}`: see `schedule_ls`"),
            }));
        }
        Ok(ScheduleRmOutput {
            profile: profile.to_string(),
            name: name.to_string(),
        })
    }
}
