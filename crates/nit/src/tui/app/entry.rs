//! [`Entry`] — a line of the list on the left: the inbox, then the
//! workers.

use crate::tui::feed::Feed;

/// What a line of the list is, by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// In the inbox: a thread with something you have not seen.
    Thread(String),
    /// In the inbox: a worker whose session ended or failed.
    Stopped(String),
    /// A worker.
    Worker(String),
}

impl Entry {
    /// The list, in order: the inbox's threads, its stopped workers, then
    /// every worker.
    pub fn list(feed: &Feed) -> Vec<Entry> {
        let threads = feed
            .inbox
            .threads
            .iter()
            .map(|t| Entry::Thread(t.id.clone()));
        let stopped = feed
            .inbox
            .stopped
            .iter()
            .map(|w| Entry::Stopped(w.id.clone()));
        let workers = feed.workers.iter().map(|w| Entry::Worker(w.id.clone()));
        threads.chain(stopped).chain(workers).collect()
    }

    pub fn in_inbox(&self) -> bool {
        !matches!(self, Entry::Worker(_))
    }
}
