//! [`InHand`] — the jobs a worker has in hand, which outlive it.
//!
//! Apalis drops a worker's jobs with it when it ends. A job cut at any
//! point leaves what it was doing half said (a row claimed and never
//! posted), while the blocking part of it goes on, so run again by the
//! next worker it would be running twice. So each job, with the write
//! that says it is done, runs on a tokio task of its own, and the next
//! worker is started once they have finished
//! ([`keep_running`](super::keep::keep_running)).

use std::future::pending;
use std::panic::resume_unwind;
use std::task::{Context, Poll};
use std::time::Duration;

use futures_util::future::BoxFuture;
use tokio::time::{error::Elapsed, timeout};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tower::{Layer, Service};

/// One task type's jobs in hand: a layer on each of its workers. They
/// are cut when `cut` is cancelled, as the daemon stops.
#[derive(Clone)]
pub struct InHand {
    jobs: TaskTracker,
    cut: CancellationToken,
}

impl InHand {
    pub(super) fn new(cut: CancellationToken) -> Self {
        let jobs = TaskTracker::new();
        // It only has to be empty to be waited for: jobs are still taken.
        jobs.close();
        Self { jobs, cut }
    }

    pub(super) fn len(&self) -> usize {
        self.jobs.len()
    }

    /// Wait until none is left, for `at_most`.
    pub(super) async fn finished(&self, at_most: Duration) -> Result<(), Elapsed> {
        timeout(at_most, self.jobs.wait()).await
    }
}

impl<S> Layer<S> for InHand {
    type Service = Finishing<S>;

    fn layer(&self, inner: S) -> Finishing<S> {
        Finishing {
            inner,
            in_hand: self.clone(),
        }
    }
}

/// A worker's service, each call of which finishes though the worker
/// does not wait for it.
#[derive(Clone)]
pub struct Finishing<S> {
    inner: S,
    in_hand: InHand,
}

impl<S, Job> Service<Job> for Finishing<S>
where
    S: Service<Job>,
    S::Future: Send + 'static,
    S::Response: Send + 'static,
    S::Error: Send + 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = BoxFuture<'static, Result<S::Response, S::Error>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, job: Job) -> Self::Future {
        let cut = self.in_hand.cut.clone();
        let running = self.inner.call(job);
        let running = self
            .in_hand
            .jobs
            .spawn(async move { cut.run_until_cancelled(running).await });
        Box::pin(async move {
            match running.await {
                Ok(Some(done)) => done,
                // Cut: the daemon is stopping, and the worker with it.
                Ok(None) => pending().await,
                Err(e) => match e.try_into_panic() {
                    // A job that panics ends its worker, as if it ran there.
                    Ok(panic) => resume_unwind(panic),
                    Err(_) => pending().await,
                },
            }
        })
    }
}
