//! Background jobs, on Apalis over the daemon's own SQLite.
//!
//! What is slow, or can fail and be tried again, is a job: setting a
//! worktree up, delivering threads, moving an issue in Linear, a look for
//! issues to pick up, pruning the queue. A job is a row in `Jobs`, in the same database as
//! everything else, so one that was running when the daemon stopped is
//! still there when it starts again, and is run again.
//!
//! The worktree row stays the truth. A job is what moves it; nothing
//! reads a job to learn how a worktree is.
//!
//! Each task type implements [`Task`]: it names its worker and registers
//! itself (storage, `WorkerBuilder`, handler) with the Apalis `Monitor`.
//! Enqueueing is the same for every type, so [`push`] is a free function
//! and [`TaskProducer`] is the handle on [`AppState`]. [`TaskWorker`]
//! registers every task type and runs the monitor.
//!
//! When a job runs is not a task's business: the
//! [`Scheduler`](crate::scheduler::Scheduler) enqueues the periodic ones.
//!
//! The Apalis migrations ship in `migrations/` with nit's own, so one
//! migrator runs both.

mod github;
mod jobs;
mod linear;
mod pickup;
mod schedules;
mod telegram;
mod threads;
mod worktrees;

use std::any::type_name;
use std::time::Duration;

use apalis::prelude::{
    BackoffConfig, IntervalStrategy, Monitor, StrategyBuilder, TaskBuilder, TaskSink,
};
use apalis_sqlite::{Config, SqliteStorage};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio::sync::watch;

use crate::database::Database;
use crate::outbox::Outbox;
use crate::runtime::Service;
use crate::state::AppState;

pub use github::{SendOutbox, WatchPrs};
pub use jobs::PruneJobs;
pub use linear::{CompleteIssue, StartIssue, WatchIssues};
pub use pickup::PickUp;
pub use schedules::RunSchedules;
pub use telegram::SendTelegram;
pub use threads::DeliverThreads;
pub use worktrees::SetUpWorktree;

/// How often an idle worker looks for a job at first.
const POLL: Duration = Duration::from_millis(100);
/// How far an idle worker backs off: the longest a new job waits.
const POLL_AT_MOST: Duration = Duration::from_secs(1);
/// How often a worker says it is alive.
const KEEP_ALIVE: Duration = Duration::from_secs(5);
/// How long a worker is silent before the jobs it held are run again:
/// how soon a job interrupted by a stop is taken up after a start.
const ORPHANED_AFTER: Duration = Duration::from_secs(20);

#[derive(Debug, thiserror::Error)]
pub enum TaskError {
    #[error("could not queue {task}: {error}")]
    Push { task: &'static str, error: String },
}

/// A self-registering background task type.
pub trait Task: Serialize + DeserializeOwned + Send + Sync + Unpin + 'static {
    /// The worker's name, and the queue its jobs are kept in.
    const WORKER_NAME: &'static str;

    /// Register this task's worker with the monitor. Each impl makes its
    /// own storage and `WorkerBuilder`, with [`config`] and
    /// [`worker_name`].
    fn register(monitor: Monitor, state: AppState) -> Monitor;
}

/// NOTE(canonical): how every task's storage is configured, for its
/// worker and for [`push`] alike, so the two agree on the queue.
pub fn config<T: Task>() -> Config {
    let poll = StrategyBuilder::new()
        .apply(IntervalStrategy::new(POLL).with_backoff(BackoffConfig::new(POLL_AT_MOST)))
        .build();
    Config::new(T::WORKER_NAME)
        .with_poll_interval(poll)
        .set_keep_alive(KEEP_ALIVE)
        .set_reenqueue_orphaned_after(ORPHANED_AFTER)
}

/// The worker's name for this run of the daemon.
///
/// Apalis refuses to register a worker under a name seen alive within
/// its keep-alive, so a daemon restarted quickly could not start its
/// workers under the last run's names. And the last run's jobs are
/// taken up again once its workers fall silent, which they only do if
/// the new ones are someone else.
pub fn worker_name<T: Task>(state: &AppState) -> String {
    format!("{}-{}", T::WORKER_NAME, state.run)
}

/// Enqueue `task` for its worker.
pub async fn push<T: Task>(task: T, db: &Database) -> Result<(), TaskError> {
    let mut storage = SqliteStorage::new_with_config(db, &config::<T>());
    storage.push(task).await.map_err(|e| TaskError::Push {
        task: short_name::<T>(),
        error: e.to_string(),
    })
}

/// Enqueue `task` for its worker to take up once `delay` has passed.
pub async fn push_in<T: Task>(delay: Duration, task: T, db: &Database) -> Result<(), TaskError> {
    let mut storage = SqliteStorage::new_with_config(db, &config::<T>());
    let later = TaskBuilder::new(task).run_after(delay).build();
    storage.push_task(later).await.map_err(|e| TaskError::Push {
        task: short_name::<T>(),
        error: e.to_string(),
    })
}

/// `SetUpWorktree`, not `nit_server::tasks::worktrees::…`.
fn short_name<T>() -> &'static str {
    let name = type_name::<T>();
    name.rsplit("::").next().unwrap_or(name)
}

/// Handle for enqueueing tasks from procedures and other tasks.
#[derive(Clone, Debug)]
pub struct TaskProducer {
    db: Database,
}

impl TaskProducer {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub async fn push<T: Task>(&self, task: T) -> Result<(), TaskError> {
        push(task, &self.db).await
    }

    pub async fn push_in<T: Task>(&self, delay: Duration, task: T) -> Result<(), TaskError> {
        push_in(delay, task, &self.db).await
    }
}

/// Registers each task type's worker and runs the Apalis monitor.
pub struct TaskWorker;

#[async_trait::async_trait]
impl Service for TaskWorker {
    type State = AppState;

    const NAME: &'static str = "tasks";

    async fn run(state: AppState, shutdown_rx: watch::Receiver<()>) {
        // What a stopped daemon left mid-post is to be sent again.
        if let Err(e) = Outbox::recover(&state.db).await {
            tracing::warn!("outbox: {e}");
        }
        let monitor = Monitor::new();
        let monitor = SetUpWorktree::register(monitor, state.clone());
        let monitor = StartIssue::register(monitor, state.clone());
        let monitor = CompleteIssue::register(monitor, state.clone());
        let monitor = WatchIssues::register(monitor, state.clone());
        let monitor = PickUp::register(monitor, state.clone());
        let monitor = DeliverThreads::register(monitor, state.clone());
        let monitor = WatchPrs::register(monitor, state.clone());
        let monitor = SendOutbox::register(monitor, state.clone());
        let monitor = SendTelegram::register(monitor, state.clone());
        let monitor = RunSchedules::register(monitor, state.clone());
        let monitor = PruneJobs::register(monitor, state);
        run_monitor(monitor, shutdown_rx).await;
    }
}

/// Run a fully-registered monitor until `shutdown_rx` fires. A job still
/// running then stays in `Jobs`, and is run again by the next daemon.
async fn run_monitor(monitor: Monitor, mut shutdown_rx: watch::Receiver<()>) {
    let monitor = monitor.on_event(|ctx, event| {
        tracing::debug!(worker = ctx.name(), ?event, "worker event");
    });

    tracing::info!("task workers started");

    tokio::select! {
        result = monitor.run() => {
            if let Err(e) = result {
                tracing::error!("task monitor error: {e}");
            }
        }
        _ = shutdown_rx.changed() => {
            tracing::info!("shutting down task workers");
        }
    }
}
