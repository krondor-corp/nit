//! `nit schedule ls [PROFILE]`.

use std::fmt;

use clap::Args;
use nit_api::schedules::{ScheduleLs, ScheduleLsOutput};

use super::line;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Ls {
    /// Only this profile's
    pub profile: Option<String>,
}

impl Render for ScheduleLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.schedules.is_empty() {
            return write!(
                f,
                "no schedules: declare one under [[profiles.<name>.schedules]], or make one \
                 with `nit schedule new`"
            );
        }
        let lines: Vec<String> = self.schedules.iter().map(line).collect();
        write!(f, "{}", lines.join("\n"))
    }
}

impl Op for Ls {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<ScheduleLsOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&ScheduleLs {
            profile: self.profile.clone(),
        })?))
    }
}
