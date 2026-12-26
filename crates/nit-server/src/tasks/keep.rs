//! [`keep_running`] — a task type's worker, started again when it ends.
//!
//! Apalis ends a worker at the first write of its own that fails (its
//! poll, its keep-alive), so a database locked for a moment is enough.
//! Its `Monitor` can start one again (`should_restart`), but at once and
//! with no wait, against a database that is still locked. So each worker
//! has a monitor of its own, and is started again from here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use apalis::prelude::{Event, Monitor};
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use super::in_hand::InHand;
use super::Task;
use crate::state::AppState;

/// The wait before a worker that ended is started again, doubled each
/// time it ends without having worked.
const WAIT: Duration = Duration::from_secs(1);
/// The longest that wait gets.
const WAIT_AT_MOST: Duration = Duration::from_secs(30);
/// How many times in a row a worker ends without having worked before it
/// is given up on.
const MOST_ENDS: u32 = 8;
/// How long the jobs of a worker that ended get to finish before it is
/// given up on: a worktree's `on_create` can take minutes.
const JOBS_FINISH_WITHIN: Duration = Duration::from_secs(10 * 60);

/// The times in a row a worker has ended without having worked.
#[derive(Default)]
struct Ends(u32);

impl Ends {
    /// It ended again, having `worked` or not since it was started: how
    /// long to wait before the next start, or none, to give up.
    fn again(&mut self, worked: bool) -> Option<Duration> {
        self.0 = if worked { 1 } else { self.0 + 1 };
        (self.0 < MOST_ENDS).then(|| (WAIT * 2u32.pow(self.0 - 1)).min(WAIT_AT_MOST))
    }
}

/// Run `T`'s worker, starting it again whenever it ends. Returns only
/// when it is given up on; dropped when the daemon stops.
pub(super) async fn keep_running<T: Task>(state: AppState, cut: CancellationToken) {
    let queue = T::WORKER_NAME;
    let in_hand = InHand::new(cut);
    let mut ends = Ends::default();
    loop {
        // A heartbeat is a write to the database that went through.
        let worked = Arc::new(AtomicBool::new(false));
        let beat = Arc::clone(&worked);
        let monitor = T::register(Monitor::new(), state.clone(), &in_hand);
        let monitor = monitor.on_event(move |ctx, event| {
            tracing::debug!(worker = ctx.name(), ?event, "worker event");
            if matches!(event, Event::HeartBeat) {
                beat.store(true, Ordering::Relaxed);
            }
        });
        let why = match monitor.run().await {
            Ok(()) => "it has no more to run".to_string(),
            Err(e) => e.to_string(),
        };
        tracing::error!("the {queue} worker ended: {}", why.trim());

        let Some(wait) = ends.again(worked.load(Ordering::Relaxed)) else {
            tracing::error!("the {queue} worker ended {MOST_ENDS} times in a row: giving up on it");
            return;
        };
        if in_hand.len() > 0 {
            tracing::info!(jobs = in_hand.len(), "{queue}: waiting for its jobs");
        }
        if in_hand.finished(JOBS_FINISH_WITHIN).await.is_err() {
            tracing::error!(
                "the {queue} worker's jobs did not finish in {JOBS_FINISH_WITHIN:?}: \
                 giving up on it"
            );
            return;
        }
        sleep(wait).await;
        tracing::info!("starting the {queue} worker again");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worker_that_keeps_ending_waits_longer_each_time_and_is_then_given_up_on() {
        let mut ends = Ends::default();
        let waits: Vec<_> = (0..MOST_ENDS)
            .map(|_| ends.again(false).map(|wait| wait.as_secs()))
            .collect();
        let expected = [1, 2, 4, 8, 16, 30, 30].map(Some);
        assert_eq!(waits[..7], expected);
        assert_eq!(waits[7], None);
    }

    #[test]
    fn a_worker_that_worked_before_it_ended_is_started_again_soon() {
        let mut ends = Ends::default();
        for _ in 1..MOST_ENDS {
            ends.again(false);
        }
        assert_eq!(ends.again(true), Some(WAIT));
    }
}
