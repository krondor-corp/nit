//! `nit schedule …` — what nit says to a profile's standing
//! worker at set times: the config's schedules, and the ones made while
//! nit runs (by you here, or by the standing worker for itself).

pub mod ls;
pub mod new;
pub mod rm;

use std::fmt;

use clap::Args;
use nit_api::schedules::{ScheduleFrom, ScheduleInfo};

use crate::cli::op::{LogSink, Op, Render};
use crate::context::AppCtx;

/// What a profile's standing worker is told at set times: list, make, remove
#[derive(Args, Debug, Clone)]
pub struct Schedule {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// List the schedules, the config's and the made ones
    #[command(visible_alias = "list")]
    (Ls, ls::Ls),
    /// Make one: said again and again, or once
    (New, new::New),
    /// Remove one that was made (one in the config is taken out there)
    (Rm, rm::Rm),
}

impl Op for Schedule {
    type Context = AppCtx;
    type Error = OpError;
    type Output = OpOutput;

    fn build_context(&self, app: AppCtx) -> Result<AppCtx, OpError> {
        Ok(app)
    }

    fn run(&self, app: AppCtx) -> Result<OpOutput, OpError> {
        self.command.run(app)
    }

    fn log_sink(&self) -> LogSink {
        self.command.log_sink()
    }
}

/// `profile name  when  (where it is kept)`, then what is said.
fn line(schedule: &ScheduleInfo) -> String {
    let when = match (&schedule.cron, &schedule.at) {
        (Some(cron), _) => cron.clone(),
        (None, Some(at)) => format!("once, at {at}"),
        (None, None) => String::new(),
    };
    let from = match schedule.from {
        ScheduleFrom::Config => "config",
        ScheduleFrom::Made => "made",
    };
    let prompt = match &schedule.prompt {
        Some(prompt) => prompt.lines().next().unwrap_or_default().to_string(),
        None => "(its prompt_file can't be read)".to_string(),
    };
    format!(
        "{} {}  {when}  ({from})\n    {prompt}",
        schedule.profile, schedule.name
    )
}

impl Render for ScheduleInfo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", line(self))
    }
}
