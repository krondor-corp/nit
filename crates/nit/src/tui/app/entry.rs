//! [`Entry`] — a line of the list on the left: the inbox, then the
//! workers, of the repo the TUI is on.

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
    /// every worker; only `repo`'s, when the TUI is on one.
    pub fn list(feed: &Feed, repo: Option<&str>) -> Vec<Entry> {
        let on = |of: &str| repo.is_none_or(|repo| repo == of);
        let threads = feed
            .inbox
            .threads
            .iter()
            .filter(|t| on(&t.repo))
            .map(|t| Entry::Thread(t.id.clone()));
        let stopped = feed
            .inbox
            .stopped
            .iter()
            .filter(|w| on(&w.repo))
            .map(|w| Entry::Stopped(w.id.clone()));
        let workers = feed
            .workers
            .iter()
            .filter(|w| on(&w.repo))
            .map(|w| Entry::Worker(w.id.clone()));
        threads.chain(stopped).chain(workers).collect()
    }

    /// How much is in the inbox outside `repo`: what the TUI says is
    /// waiting elsewhere.
    pub fn elsewhere(feed: &Feed, repo: &str) -> usize {
        let threads = feed.inbox.threads.iter().filter(|t| t.repo != repo);
        let stopped = feed.inbox.stopped.iter().filter(|w| w.repo != repo);
        threads.count() + stopped.count()
    }

    pub fn in_inbox(&self) -> bool {
        !matches!(self, Entry::Worker(_))
    }
}
