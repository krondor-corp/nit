//! `schedule_ls` — a profile's schedules, the config's and the made
//! ones.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::schedules::ScheduleLsOutput;

use super::{declared, made, profile_of};
use crate::schedules::Made;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::schedules::ScheduleLs;

#[async_trait]
impl Procedure for ScheduleLs {
    fn description() -> &'static str {
        "Lists what nit says to a profile's standing worker at set times: the schedules its \
         config declares (`from: config`, changed there) and the ones made with `schedule_new` \
         (`from: made`, removed with `schedule_rm`). One to be said once has `at`, and is gone \
         once said. A standing worker sees its own."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ScheduleLsOutput, ProcedureError> {
        let profile = profile_of(self.profile.as_deref(), ctx).await?;
        let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
        let mut schedules: Vec<_> = config
            .homes()
            .filter(|(p, _)| profile.as_ref().is_none_or(|name| p.name() == name))
            .flat_map(|(p, home)| home.schedules().iter().map(|s| declared(p.name(), s)))
            .collect();
        let kept = Made::ls(profile.as_ref(), &ctx.state.db).await?;
        schedules.extend(kept.iter().map(made));
        schedules.sort_by(|a, b| (&a.profile, &a.name).cmp(&(&b.profile, &b.name)));
        Ok(ScheduleLsOutput { schedules })
    }
}
