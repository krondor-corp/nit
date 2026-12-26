//! [`Scheduler`] — enqueues the periodic jobs: a look for issues to pick
//! up every `NIT_PICKUP_INTERVAL` seconds, a look at workers' PRs and
//! at their issues every minute, a look at profiles' schedules twice a minute, and a prune of
//! the job queue every hour. And, too small and
//! too frequent to be a job, a look at running workers' sessions every
//! few seconds, so one that ends is heard of with nobody asking; and
//! showing a standing worker at work as typing on its Telegram bot.
//!
//! A `Service` with one interval per job. Keeping "when" here and "what"
//! in the tasks means either job can also be enqueued by hand without
//! duplicating it. Add a job: add a ticker and a `select!` arm.

use std::time::Duration;

use tokio::sync::watch;
use tokio::time::{interval, interval_at, Instant, MissedTickBehavior};

use crate::runtime::Service;
use crate::state::AppState;
use crate::tasks::{
    PickUp, PruneJobs, RunSchedules, SendOutbox, SendTelegram, WatchIssues, WatchPrs,
};
use crate::telegram::Listener;
use crate::worktrees::Worktree;

/// How often workers' PRs, and their issues, are looked at.
const PRS_EVERY: Duration = Duration::from_secs(60);

/// How often running workers' sessions are looked at.
const SESSIONS_EVERY: Duration = Duration::from_secs(5);

/// How often a standing worker at work is shown as typing on Telegram,
/// which shows it for five seconds.
const TYPING_EVERY: Duration = Duration::from_secs(4);
/// How often profiles' schedules are looked at: more than once in each
/// minute one can be due in, so a late tick does not skip a minute.
const SCHEDULES_EVERY: Duration = Duration::from_secs(25);
/// How often the job queue is pruned.
const PRUNE_EVERY: Duration = Duration::from_secs(60 * 60);

pub struct Scheduler;

#[async_trait::async_trait]
impl Service for Scheduler {
    type State = AppState;

    const NAME: &'static str = "scheduler";

    async fn run(state: AppState, mut shutdown_rx: watch::Receiver<()>) {
        let every = Duration::from_secs(state.environment.pickup_interval_secs.max(1));
        // The first look is one interval in: a daemon starting is not a
        // reason to take work on.
        let mut pickup = interval_at(Instant::now() + every, every);
        pickup.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut prs = interval_at(Instant::now() + PRS_EVERY, PRS_EVERY);
        prs.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut sessions = interval(SESSIONS_EVERY);
        sessions.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut typing = interval(TYPING_EVERY);
        typing.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut schedules = interval(SCHEDULES_EVERY);
        schedules.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut prune = interval(PRUNE_EVERY);
        prune.set_missed_tick_behavior(MissedTickBehavior::Delay);
        tracing::info!(pickup = ?every, prune = ?PRUNE_EVERY, "scheduler started");

        loop {
            tokio::select! {
                _ = pickup.tick() => {
                    if let Err(e) = state.tasks.push_periodic(PickUp {}).await {
                        tracing::error!("{e}");
                    }
                }
                _ = prs.tick() => {
                    if let Err(e) = state.tasks.push_periodic(WatchPrs {}).await {
                        tracing::error!("{e}");
                    }
                    if let Err(e) = state.tasks.push_periodic(WatchIssues {}).await {
                        tracing::error!("{e}");
                    }
                    // What did not post last time is tried again.
                    if let Err(e) = state.tasks.push_periodic(SendOutbox {}).await {
                        tracing::error!("{e}");
                    }
                    if let Err(e) = state.tasks.push_periodic(SendTelegram {}).await {
                        tracing::error!("{e}");
                    }
                }
                _ = sessions.tick() => {
                    if let Err(e) = Worktree::observe_running(&state).await {
                        tracing::error!("looking at running sessions: {e}");
                    }
                }
                _ = typing.tick() => {
                    // On a task of its own: Telegram being slow holds up
                    // nothing here.
                    let state = state.clone();
                    tokio::spawn(async move {
                        if let Err(e) = Listener::show_at_work(&state).await {
                            tracing::error!("showing standing workers at work: {e}");
                        }
                    });
                }
                _ = schedules.tick() => {
                    if let Err(e) = state.tasks.push_periodic(RunSchedules {}).await {
                        tracing::error!("{e}");
                    }
                }
                _ = prune.tick() => {
                    if let Err(e) = state.tasks.push_periodic(PruneJobs {}).await {
                        tracing::error!("{e}");
                    }
                }
                _ = shutdown_rx.changed() => {
                    tracing::info!("shutting down the scheduler");
                    return;
                }
            }
        }
    }
}
