//! `nit schedule rm PROFILE NAME`.

use std::fmt;

use clap::Args;
use nit_api::schedules::{ScheduleRm, ScheduleRmOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Rm {
    /// The profile it is of
    pub profile: String,

    /// The schedule's name
    pub name: String,
}

impl Render for ScheduleRmOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "removed {}'s schedule {}", self.profile, self.name)
    }
}

impl Op for Rm {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<ScheduleRmOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&ScheduleRm {
            profile: Some(self.profile.clone()),
            name: self.name.clone(),
        })?))
    }
}
