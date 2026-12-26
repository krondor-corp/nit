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
//! keeps every task type's worker running, starting again one that ends.
//!
//! When a job runs is not a task's business: the
//! [`Scheduler`](crate::scheduler::Scheduler) enqueues the periodic ones.
//!
//! The Apalis migrations ship in `migrations/` with nit's own, so one
//! migrator runs both.

mod github;
mod in_hand;
mod jobs;
mod keep;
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
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::database::Database;
use crate::outbox::Outbox;
use crate::runtime::Service;
use crate::state::AppState;

use keep::keep_running;

pub use github::{SendOutbox, WatchPrs};
pub use in_hand::InHand;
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
    /// own storage and `WorkerBuilder`, with [`config`], [`worker_name`]
    /// and the layer `in_hand`. Called for each start of the worker.
    fn register(monitor: Monitor, state: AppState, in_hand: &InHand) -> Monitor;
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

/// The worker's name, for one start of it.
///
/// Apalis refuses to register a worker under a name seen alive within
/// its keep-alive, so neither a daemon restarted quickly nor a worker
/// started again could have the last one's name. And the last one's
/// jobs are taken up again once it falls silent, which it only does if
/// the new one is someone else.
pub fn worker_name<T: Task>() -> String {
    format!("{}-{}", T::WORKER_NAME, Uuid::new_v4())
}

/// Enqueue `task` for its worker.
pub async fn push<T: Task>(task: T, db: &Database) -> Result<(), TaskError> {
    let mut storage = SqliteStorage::new_with_config(db, &config::<T>());
    storage.push(task).await.map_err(|e| TaskError::Push {
        task: short_name::<T>(),
        error: e.to_string(),
    })
}

/// Enqueue the periodic `task`, unless one is waiting already: that one
/// will do, and while the worker is away the queue does not grow.
pub async fn push_periodic<T: Task>(task: T, db: &Database) -> Result<(), TaskError> {
    let waiting: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM Jobs WHERE job_type = ? AND status = 'Pending')",
    )
    .bind(T::WORKER_NAME)
    .fetch_one(&**db)
    .await
    .map_err(|e| TaskError::Push {
        task: short_name::<T>(),
        error: e.to_string(),
    })?;
    if waiting {
        return Ok(());
    }
    push(task, db).await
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

    pub async fn push_periodic<T: Task>(&self, task: T) -> Result<(), TaskError> {
        push_periodic(task, &self.db).await
    }

    pub async fn push_in<T: Task>(&self, delay: Duration, task: T) -> Result<(), TaskError> {
        push_in(delay, task, &self.db).await
    }
}

/// Keeps every task type's worker running.
pub struct TaskWorker;

#[async_trait::async_trait]
impl Service for TaskWorker {
    type State = AppState;

    const NAME: &'static str = "tasks";

    /// Until `shutdown_rx` fires, or a worker is given up on: the daemon
    /// then stops with an error, rather than live on half working. A job
    /// still running then stays in `Jobs`, and is run again by the next
    /// daemon.
    async fn run(state: AppState, mut shutdown_rx: watch::Receiver<()>) {
        // What a stopped daemon left mid-post is to be sent again.
        if let Err(e) = Outbox::recover(&state.db).await {
            tracing::warn!("outbox: {e}");
        }
        let cut = CancellationToken::new();
        let _cut_when_done = cut.clone().drop_guard();
        let mut workers = JoinSet::new();
        workers.spawn(keep_running::<SetUpWorktree>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<StartIssue>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<CompleteIssue>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<WatchIssues>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<PickUp>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<DeliverThreads>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<WatchPrs>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<SendOutbox>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<SendTelegram>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<RunSchedules>(state.clone(), cut.clone()));
        workers.spawn(keep_running::<PruneJobs>(state, cut));
        tracing::info!("task workers started");

        tokio::select! {
            ended = workers.join_next() => {
                if let Some(Err(e)) = ended {
                    tracing::error!("a task worker could not be kept running: {e}");
                }
            }
            _ = shutdown_rx.changed() => tracing::info!("shutting down task workers"),
        }
        workers.shutdown().await;
    }
}
