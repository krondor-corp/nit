//! [`Feed`] — what the TUI shows of the daemon, read about once a second
//! by a thread of its own, so the screen never waits on it. Threads are
//! read for the repo it is on ([`Watching`]): they are kept for good, and
//! the other repos' are only counted, from the inbox.

use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use nit_api::repos::{RepoInfo, RepoLs};
use nit_api::threads::{Inbox, InboxOutput, ThreadInfo, ThreadLs};
use nit_api::worktrees::{WorktreeInfo, WorktreeLs};

use crate::cli::client::{Client, ClientError};

/// The repo the TUI is on, shared with the thread that reads the feed.
pub type Watching = Arc<Mutex<Option<String>>>;

/// How often the daemon is read.
const EVERY: Duration = Duration::from_secs(1);

/// The repos, the workers, the inbox, and the threads of the repo it is
/// on, as the daemon last said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Feed {
    pub repos: Vec<RepoInfo>,
    pub workers: Vec<WorktreeInfo>,
    pub inbox: InboxOutput,
    pub threads: Vec<ThreadInfo>,
}

impl Feed {
    /// Read it now, with `repo`'s threads (every repo's, with none).
    pub fn read(client: &Client, repo: Option<&str>) -> Result<Self, ClientError> {
        let threads = ThreadLs {
            repo: repo.map(str::to_string),
            ..ThreadLs::default()
        };
        Ok(Self {
            repos: client.call(&RepoLs {})?.repos,
            workers: client
                .call(&WorktreeLs {
                    agents: true,
                    ..WorktreeLs::default()
                })?
                .worktrees,
            inbox: client.call(&Inbox {})?,
            threads: client.call(&threads)?.threads,
        })
    }

    /// Read it every second, on a thread, until what it is sent to is
    /// dropped. A read that fails is sent as what it said.
    pub fn follow(socket: &Path, watching: Watching) -> Receiver<Result<Self, String>> {
        let (send, receive) = mpsc::channel();
        let client = Client::new(socket);
        thread::spawn(move || loop {
            thread::sleep(EVERY);
            let repo = watching.lock().map(|repo| repo.clone()).unwrap_or_default();
            let read = Self::read(&client, repo.as_deref()).map_err(|e| e.to_string());
            if send.send(read).is_err() {
                return;
            }
        });
        receive
    }

    pub fn worker(&self, id: &str) -> Option<&WorktreeInfo> {
        self.workers
            .iter()
            .chain(&self.inbox.stopped)
            .find(|worker| worker.id == id)
    }

    pub fn thread(&self, id: &str) -> Option<&ThreadInfo> {
        self.threads.iter().find(|thread| thread.id == id)
    }

    /// A worker's threads, newest first.
    pub fn threads_of<'a>(
        &'a self,
        worker: &'a WorktreeInfo,
    ) -> impl Iterator<Item = &'a ThreadInfo> + 'a {
        self.threads
            .iter()
            .filter(|thread| thread.repo == worker.repo && thread.branch == worker.branch)
    }
}
