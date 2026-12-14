//! [`Changes`] — what the daemon says has changed, to whoever is
//! listening on `GET /events`.
//!
//! One broadcast channel, carried by the [`Database`](crate::database::Database)
//! so that every model, which writes through it, can say what it wrote.
//!
//! NOTE(canonical): a model says a change after the write that made it
//! has committed, never inside its transaction, so a client that reads
//! again on hearing it reads what was said. A worker says so as it reads
//! itself back after a write (`Worktree::changed`), a thread likewise
//! (`Thread::changed`).

use std::sync::Arc;

use tokio::sync::{broadcast, watch};

use nit_api::events::Change;

/// How many changes a listener may fall behind before it is told it
/// lagged and must read everything again.
const BEHIND: usize = 1024;

#[derive(Debug, Clone)]
pub struct Changes {
    sender: broadcast::Sender<Change>,
    /// Set when the daemon stops: every listener's stream ends, so the
    /// server is not kept waiting on them.
    closing: Arc<watch::Sender<bool>>,
}

/// One listener: the changes said since it subscribed.
pub struct Listener {
    changes: broadcast::Receiver<Change>,
    closing: watch::Receiver<bool>,
}

impl Default for Changes {
    fn default() -> Self {
        Self {
            sender: broadcast::channel(BEHIND).0,
            closing: Arc::new(watch::channel(false).0),
        }
    }
}

impl Changes {
    /// Say `change`. Nobody listening is not an error.
    pub fn say(&self, change: Change) {
        let _ = self.sender.send(change);
    }

    pub fn listen(&self) -> Listener {
        Listener {
            changes: self.sender.subscribe(),
            closing: self.closing.subscribe(),
        }
    }

    /// The daemon is stopping: every listener hears no more.
    pub fn close(&self) {
        self.closing.send_replace(true);
    }
}

impl Listener {
    /// The next change; [`Change::Lagged`] for those it fell too far
    /// behind to hear; `None` once the daemon is stopping.
    pub async fn next(&mut self) -> Option<Change> {
        if *self.closing.borrow() {
            return None;
        }
        tokio::select! {
            heard = self.changes.recv() => match heard {
                Ok(change) => Some(change),
                Err(broadcast::error::RecvError::Lagged(_)) => Some(Change::Lagged {}),
                Err(broadcast::error::RecvError::Closed) => None,
            },
            _ = self.closing.wait_for(|closing| *closing) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worker(n: usize) -> Change {
        Change::Worker {
            worker: n.to_string(),
            repo: "nit".into(),
            branch: "main".into(),
        }
    }

    #[tokio::test]
    async fn a_listener_hears_what_is_said_after_it_listens() {
        let changes = Changes::default();
        changes.say(worker(0));
        let mut listener = changes.listen();
        changes.say(worker(1));
        assert_eq!(listener.next().await, Some(worker(1)));
    }

    #[tokio::test]
    async fn a_listener_too_far_behind_is_told_it_lagged_and_then_hears_on() {
        let changes = Changes::default();
        let mut listener = changes.listen();
        for n in 0..BEHIND + 1 {
            changes.say(worker(n));
        }
        assert_eq!(listener.next().await, Some(Change::Lagged {}));
        assert_eq!(listener.next().await, Some(worker(1)));
    }

    #[tokio::test]
    async fn a_listener_hears_nothing_once_the_daemon_is_stopping() {
        let changes = Changes::default();
        let mut listener = changes.listen();
        changes.close();
        changes.say(worker(0));
        assert_eq!(listener.next().await, None);
    }
}
