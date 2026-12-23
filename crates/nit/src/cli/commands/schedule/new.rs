//! `nit schedule new PROFILE NAME (--cron … | --at … | --in …) PROMPT`.

use clap::{ArgGroup, Args};
use nit_api::schedules::{ScheduleInfo, ScheduleNew};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
#[command(group(ArgGroup::new("when").required(true)))]
pub struct New {
    /// The profile whose standing worker is told
    pub profile: String,

    /// What to call it
    pub name: String,

    /// What nit says to the standing worker then
    pub prompt: String,

    /// Again and again: five cron fields, on the daemon's clock ("0 9 * * 1-5")
    #[arg(long, group = "when")]
    pub cron: Option<String>,

    /// Once, at an RFC 3339 time (2026-12-24T09:00:00-05:00)
    #[arg(long, group = "when")]
    pub at: Option<String>,

    /// Once, this many minutes from now
    #[arg(long = "in", value_name = "MINUTES", group = "when")]
    pub in_minutes: Option<u32>,
}

impl Op for New {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<ScheduleInfo>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&ScheduleNew {
            profile: Some(self.profile.clone()),
            name: self.name.clone(),
            cron: self.cron.clone(),
            at: self.at.clone(),
            in_minutes: self.in_minutes,
            prompt: self.prompt.clone(),
        })?))
    }
}
