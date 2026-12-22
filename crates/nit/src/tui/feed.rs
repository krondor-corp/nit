//! [`Feed`] — what the TUI shows of the daemon, read by a thread of its
//! own, so the screen never waits on it: whenever the daemon says
//! something changed (`/events`), and every so often while it can't be
//! heard. Threads are read for the repo it is on ([`Watching`]): they are
//! kept for good, and the other repos' are only counted, from the inbox.
//! What agents do is passed on as it is heard ([`Update::Step`]).

use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use nit_api::events::Change;
use nit_api::repos::{RepoInfo, RepoLs};
use nit_api::threads::{Inbox, InboxOutput, ThreadInfo, ThreadLs};
use nit_api::workers::StepInfo;
use nit_api::worktrees::{WorktreeInfo, WorktreeLs};

use crate::cli::client::{Client, ClientError};

/// Listen to the daemon's changes, telling `heard` of each (and `updates`
/// of a step, which needs no read), and listen again whenever the stream
/// ends, until nobody is told any more.
fn listen(socket: &Path, heard: &Sender<Heard>, updates: &Sender<Update>) {
    let client = Client::new(socket);
    loop {
        if let Ok(changes) = client.listen() {
            if heard.send(Heard::Up).is_err() {
                return;
            }
            for change in changes {
                let told = match change {
                    Change::Step {
                        repo, branch, step, ..
                    } => updates.send(Update::Step { repo, branch, step }).is_ok(),
                    Change::Lagged {} => {
                        updates.send(Update::Missed).is_ok() && heard.send(Heard::Change).is_ok()
                    }
                    Change::Worker { .. } | Change::Thread { .. } => {
                        heard.send(Heard::Change).is_ok()
                    }
                };
                if !told {
                    return;
                }
            }
            if heard.send(Heard::Down).is_err() {
                return;
            }
        }
        thread::sleep(AGAIN);
    }
}

/// The repo the TUI is on, shared with the thread that reads the feed.
pub type Watching = Arc<Mutex<Option<String>>>;

/// How often the daemon is read while its changes can't be heard.
const UNHEARD: Duration = Duration::from_secs(30);

/// How long after the stream of changes ends it is listened to again.
const AGAIN: Duration = Duration::from_secs(2);

/// What the listening thread tells the reading one.
enum Heard {
    /// Listening: whatever was missed is to be read.
    Up,
    /// Something changed.
    Change,
    /// No longer listening.
    Down,
}

/// What the screen is told.
#[derive(Debug)]
pub enum Update {
    /// Everything it shows but steps, read again; or why it couldn't be.
    Feed(Result<Feed, String>),
    /// An agent did something.
    Step {
        repo: String,
        branch: String,
        step: Box<StepInfo>,
    },
    /// Steps may have gone unheard: those shown are to be read again.
    Missed,
}

/// The repos, the workers, the inbox, and the threads of the repo it is
/// on, as the daemon last said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Feed {
    /// The repo its threads are of: what it was read for.
    pub repo: Option<String>,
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
            repo: repo.map(str::to_string),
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

    /// Read it on a thread, whenever the daemon says something changed,
    /// until what it is sent to is dropped. A read that fails is sent as
    /// what it said. Steps are sent as they are heard.
    pub fn follow(socket: &Path, watching: Watching) -> Receiver<Update> {
        let (send, receive) = mpsc::channel();
        let (heard, hearing) = mpsc::channel();
        let at = socket.to_path_buf();
        let updates = send.clone();
        thread::spawn(move || listen(&at, &heard, &updates));
        let client = Client::new(socket);
        thread::spawn(move || {
            let mut up = false;
            let mut read_at = Instant::now();
            loop {
                let wait = match up {
                    true => Duration::MAX,
                    false => UNHEARD.saturating_sub(read_at.elapsed()),
                };
                match hearing.recv_timeout(wait) {
                    Ok(Heard::Down) => {
                        up = false;
                        continue;
                    }
                    Ok(Heard::Up) => up = true,
                    Ok(Heard::Change) => {}
                    Err(RecvTimeoutError::Timeout) => {
                        if send.send(Update::Missed).is_err() {
                            return;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                // What else has come is read with it, in the one read.
                while let Ok(more) = hearing.try_recv() {
                    match more {
                        Heard::Down => up = false,
                        Heard::Up => up = true,
                        Heard::Change => {}
                    }
                }
                let repo = watching.lock().map(|repo| repo.clone()).unwrap_or_default();
                let read = Self::read(&client, repo.as_deref()).map_err(|e| e.to_string());
                read_at = Instant::now();
                if send.send(Update::Feed(read)).is_err() {
                    return;
                }
            }
        });
        receive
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
