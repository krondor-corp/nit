//! [`App`] — the TUI's state, and what each key does to it.
//!
//! It is on one repo, and in it on one worker. For that worker it shows
//! a [`Page`]: its tabs, its threads, its steps, its changes and its
//! reviews (`tab`); one thread, as a conversation; or what changed by one of its messages.
//! Changes are a list of files, each opened on its own. `c` writes
//! whatever fits where you are: a new thread from the worker, the next
//! message from inside a thread.
//!
//! Everything it shows is the daemon's: the [`Feed`] it is given as the
//! daemon changes, and diffs it reads as you open them. Everything it does
//! is a procedure call. What has to happen off its screen (your editor, a
//! worker's session) it hands back as an [`Outside`] for the loop to run.

mod anchor;
mod changes;
mod compose;
mod conversation;
mod doing;
mod group;
mod new_work;
mod outside;
mod picker;
mod reviews;
mod steps;
mod view;

use std::collections::HashMap;
use std::env;
use std::mem;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use nit_api::agents::AgentLs;
use nit_api::linear::IssueNew;
use nit_api::repos::RepoIssues;
use nit_api::reviews::{ReviewDiscard, ReviewFind, ReviewInfo, ReviewLs, ReviewSend, ReviewStart};
use nit_api::threads::{
    Outcome, ThreadClose, ThreadComment, ThreadInfo, ThreadSay, ThreadSeen, ThreadState,
};
use nit_api::workers::{
    PrMode, StepInfo, WorkerAttach, WorkerLook, WorkerOpen, WorkerSpawn, WorkerSteps, MAX_STEPS,
};
use nit_api::worktrees::{WorktreeDiff, WorktreeInfo, WorktreeRm, WorktreeStrays};

pub use anchor::{Anchor, AnchorError};
pub use changes::{Changes, Entry};
pub use compose::{Compose, IssueText};
pub use conversation::{Conversation, Step};
pub use doing::{Doing, Tally};
pub use group::{Group, Row as ThreadRow};
pub use new_work::{Chosen, Done, NewWork, Pick, Wizard, NEW};
pub use outside::Outside;
pub use picker::Picker;
pub use reviews::ReviewsPage;
pub use steps::{StepRow, StepsPage};
pub use view::{DiffView, Inline, Item, Placed};

use crate::cli::client::{Client, ClientError};
use crate::tui::diff::Diff;
use crate::tui::feed::{Feed, Update, Watching};
use crate::tui::highlight::Highlighter;
use crate::tui::keys::Action;
use crate::tui::memory::Memory;

/// How a failed read of the feed starts, so a later good read clears it.
const UNREACHABLE: &str = "the daemon did not answer: ";

/// What is shown for the worker.
pub enum Page {
    /// The repo's workers, each in brief: where the TUI opens, and what
    /// `space w` comes back to.
    Workers,
    /// A worker's threads.
    Threads,
    /// What a worker's agent did and what was said, as it happened.
    Steps(StepsPage),
    /// One thread: its messages, and what changed by each.
    Thread(Conversation),
    /// A diff's files, or one of them open.
    Changes(ChangesPage),
    /// A worker's reviews, or the threads of one.
    Reviews(ReviewsPage),
}

pub struct ChangesPage {
    pub changes: Changes,
    pub of: DiffOf,
    /// The file open, if one is.
    pub open: Option<Box<FileView>>,
    /// From each snapshot a thread's lines are of to `changes.to`: how
    /// to follow its lines here. None for one that can't be read.
    pub followed: HashMap<String, Option<Diff>>,
}

impl ChangesPage {
    /// `changes` of `of`, as a list, no file open.
    pub fn new(changes: Changes, of: DiffOf) -> Self {
        Self {
            changes,
            of,
            open: None,
            followed: HashMap::new(),
        }
    }
}

/// One file's diff, open.
pub struct FileView {
    /// Which, in `changes.files`.
    pub file: usize,
    pub view: DiffView,
}

/// Whose changes a [`ChangesPage`] is.
pub enum DiffOf {
    /// The worker's, from its base to now: its changes tab. `c` starts
    /// a thread.
    Worker,
    /// What changed by a message of a thread (or since the last): `c`
    /// replies in it. Going back is to the conversation.
    Message(Conversation),
}

/// The line at the bottom: what just happened, or what went wrong, for
/// a few seconds ([`Status::shown`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub text: String,
    pub failed: bool,
    /// When it was said.
    pub at: Option<Instant>,
}

/// How long what just happened is shown; what went wrong, twice that.
const SHOWN_FOR: Duration = Duration::from_secs(4);

impl Status {
    fn new(text: String, failed: bool) -> Self {
        Self {
            text,
            failed,
            at: Some(Instant::now()),
        }
    }

    /// What is shown now: nothing, once it has been up long enough.
    pub fn shown(&self, now: Instant) -> &str {
        let lasts = match self.failed {
            true => SHOWN_FOR * 2,
            false => SHOWN_FOR,
        };
        match self.at {
            Some(at) if now.duration_since(at) < lasts => &self.text,
            _ => "",
        }
    }
}

pub struct App {
    client: Client,
    highlighter: Highlighter,
    pub feed: Feed,
    /// The repo the TUI is on. None only when there are no repos.
    pub repo: Option<String>,
    /// Where it was: the repo, and the worker in each.
    pub memory: Memory,
    /// The repo it is on, told to the thread that reads the feed.
    pub watching: Watching,
    /// The worker the TUI is on, by id.
    pub worker: Option<String>,
    pub page: Page,
    /// The changes tab of the worker, by id, as you left it: where you
    /// come back to.
    left_changes: Option<(String, ChangesPage)>,
    /// Where a conversation opened from a file's diff goes back to.
    back_to: Option<Page>,
    /// `X` was pressed once: the next `X` throws the review away.
    pub discarding: bool,
    /// `D` was pressed once on this worker, by id: the next `D` ends it.
    pub pruning: Option<String>,
    /// The cursor in the worker's threads.
    /// The cursor in the worker's threads, as listed (`thread_rows`).
    pub threads_at: usize,
    /// Whether its resolved threads are shown.
    pub show_resolved: bool,
    /// Each worker's open review, by worker id.
    pub reviews: HashMap<String, ReviewInfo>,
    /// Choosing the repo (`p`), while open.
    pub picker: Option<Picker>,
    /// The new-work screen (`S`), while open.
    pub new_work: Option<NewWork>,
    /// The diff's height, as last drawn: what half a page is.
    pub diff_height: usize,
    pub status: Status,
    pub help: bool,
    /// The leader (`space`) was pressed: the next key is its.
    pub leader: bool,
    pub quit: bool,
}

impl App {
    pub fn new(client: Client, feed: Feed) -> Self {
        Self {
            client,
            highlighter: Highlighter::default(),
            feed,
            repo: None,
            memory: Memory::default(),
            watching: Watching::default(),
            worker: None,
            page: Page::Workers,
            left_changes: None,
            back_to: None,
            discarding: false,
            pruning: None,
            threads_at: 0,
            show_resolved: false,
            reviews: HashMap::new(),
            picker: None,
            new_work: None,
            diff_height: 20,
            status: Status::default(),
            help: false,
            leader: false,
            quit: false,
        }
    }

    /// What the feed's thread says.
    pub fn hear(&mut self, update: Update) {
        match update {
            Update::Feed(read) => self.feed_in(read),
            Update::Step { repo, branch, step } => self.step_in(&repo, &branch, *step),
            Update::Missed => {
                if matches!(self.page, Page::Steps(_)) {
                    self.read_steps();
                }
            }
        }
    }

    /// An agent did something: shown, if it is the one whose steps are.
    fn step_in(&mut self, repo: &str, branch: &str, step: StepInfo) {
        let ours = self
            .worker()
            .is_some_and(|worker| worker.repo == repo && worker.branch == branch);
        if ours {
            self.change_steps(|page| page.timeline.hear(step));
        }
    }

    /// Change the steps shown, if they are.
    fn change_steps(&mut self, change: impl FnOnce(&mut StepsPage)) {
        let following = self.following_steps();
        if let Page::Steps(page) = &mut self.page {
            change(page);
        }
        self.settle_steps(following);
    }

    /// Whether the cursor is on the last line of the steps: what comes
    /// after is then followed.
    fn following_steps(&self) -> bool {
        matches!(&self.page, Page::Steps(page) if page.at >= self.last_step_row())
    }

    /// The steps' cursor, after what is listed changed: on the last line
    /// if it was `following`.
    fn settle_steps(&mut self, following: bool) {
        let last = self.last_step_row();
        if let Page::Steps(page) = &mut self.page {
            page.at = match following {
                true => last,
                false => page.at.min(last),
            };
        }
    }

    fn last_step_row(&self) -> usize {
        self.step_rows().len().saturating_sub(1)
    }

    /// The steps tab as listed: none when it is not shown.
    pub fn step_rows(&self) -> Vec<StepRow<'_>> {
        match &self.page {
            Page::Steps(page) => page.rows(&self.threads(), self.worker()),
            _ => Vec::new(),
        }
    }

    /// The newest steps of the worker, read into the steps tab.
    fn read_steps(&mut self) {
        let Some(worker) = self.worker() else {
            return;
        };
        let read = self.client.call(&WorkerSteps {
            repo: worker.repo.clone(),
            branch: worker.branch.clone(),
            brief: true,
            limit: Some(MAX_STEPS),
            ..WorkerSteps::default()
        });
        match read {
            Ok(read) => self.change_steps(|page| page.timeline.newest(read.steps, MAX_STEPS)),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// The steps before the first shown, read: the cursor stays on what
    /// it was above.
    fn read_earlier_steps(&mut self) {
        let (Some(worker), Page::Steps(page)) = (self.worker(), &self.page) else {
            return;
        };
        let read = self.client.call(&WorkerSteps {
            repo: worker.repo.clone(),
            branch: worker.branch.clone(),
            before: page.timeline.first(),
            brief: true,
            limit: Some(MAX_STEPS),
            ..WorkerSteps::default()
        });
        let was = self.step_rows().len();
        match read {
            Ok(read) => {
                if let Page::Steps(page) = &mut self.page {
                    page.timeline.before(read.steps, MAX_STEPS);
                }
                let more = self.step_rows().len().saturating_sub(was);
                if let Page::Steps(page) = &mut self.page {
                    page.at += more;
                }
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// The worker's steps tab, on its latest.
    fn open_steps(&mut self) {
        self.page = Page::Steps(StepsPage::default());
        self.settle_steps(true);
        self.read_steps();
    }

    /// What the daemon said, read by the feed's thread.
    pub fn feed_in(&mut self, read: Result<Feed, String>) {
        match read {
            Ok(feed) => {
                if self.status.failed && self.status.text.starts_with(UNREACHABLE) {
                    self.status = Status::default();
                }
                // A read begun before the repo changed is the last
                // repo's: the next one is this one's.
                if feed.repo == self.repo {
                    self.set_feed(feed);
                }
            }
            Err(error) => self.fail(format!("{UNREACHABLE}{error}")),
        }
    }

    fn set_feed(&mut self, feed: Feed) {
        // The thread the cursor is on, to stay on it: the list is in a
        // new order whenever one of them changes.
        let on = match self.thread_rows().get(self.threads_at) {
            Some(ThreadRow::Thread(thread)) => Some(thread.id.clone()),
            _ => None,
        };
        // The messages among the steps are the feed's.
        let following = self.following_steps();
        self.feed = feed;
        self.settle_steps(following);
        let known = self
            .worker
            .as_ref()
            .is_some_and(|id| self.workers().iter().any(|worker| worker.id == *id));
        if !known {
            self.worker = self.workers().first().map(|worker| worker.id.clone());
            self.page = Page::Workers;
        }
        let rows = self.thread_rows();
        let found = on.and_then(|id| {
            rows.iter()
                .position(|row| matches!(row, ThreadRow::Thread(t) if t.id == id))
        });
        self.threads_at = found.unwrap_or(self.threads_at.min(rows.len().saturating_sub(1)));
        // Something was said in the thread that is open: what changed by
        // each message is read again.
        if let Page::Thread(open) = &self.page {
            let said = self.feed.thread(&open.thread).map(|t| t.messages.len());
            if said.is_some_and(|said| said != open.steps.len()) {
                self.reload_conversation();
            }
        }
        self.place_threads();
    }

    /// The worker's threads on the file open in its changes, each under
    /// its lines: where they are now if they were written on another
    /// snapshot, followed through the diff from that one to this.
    fn place_threads(&mut self) {
        let Some(worker) = self.worker().cloned() else {
            return;
        };
        let Page::Changes(page) = &mut self.page else {
            return;
        };
        let Some(open) = page.open.as_mut() else {
            return;
        };
        if !matches!(page.of, DiffOf::Worker) {
            return;
        }
        let path = page.changes.files[open.file].path.clone();
        let to = page.changes.to.clone();
        let mut placed = Vec::new();
        for thread in self.feed.threads_of(&worker) {
            if thread.path.as_deref() != Some(path.as_str()) {
                continue;
            }
            let at = match (thread.lines, thread.snapshot.as_deref()) {
                (Some(lines), Some(of)) if of == to => Placed::Lines {
                    start: lines.start,
                    end: lines.end,
                },
                (Some(lines), Some(of)) => {
                    let followed = page.followed.entry(of.to_string()).or_insert_with(|| {
                        let read = self.client.call(&WorktreeDiff {
                            repo: worker.repo.clone(),
                            branch: worker.branch.clone(),
                            from: Some(of.to_string()),
                            to: Some(to.clone()),
                        });
                        read.ok().map(|read| Diff::parse(&read.diff))
                    });
                    match followed
                        .as_ref()
                        .and_then(|diff| diff.follow_lines(&path, lines.start, lines.end))
                    {
                        Some((start, end)) => Placed::Lines { start, end },
                        None => Placed::Outdated,
                    }
                }
                _ => Placed::File,
            };
            placed.push((thread.clone(), at));
        }
        open.view.set_threads(placed);
    }

    /// The feed, read now: after you change something, so it shows at
    /// once.
    fn reread(&mut self) {
        match Feed::read(&self.client, self.repo.as_deref()) {
            Ok(feed) => self.set_feed(feed),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Be on `repo`, on its first worker.
    pub fn go_to(&mut self, repo: Option<String>) {
        let changed = repo != self.repo;
        self.repo = repo;
        if let Ok(mut watching) = self.watching.lock() {
            watching.clone_from(&self.repo);
        }
        if changed {
            // Its threads, now: not the last repo's until the next read.
            self.reread();
        }
        let last = self
            .repo
            .as_deref()
            .and_then(|repo| self.memory.worker_in(repo));
        let workers = self.workers();
        let worker = workers
            .iter()
            .find(|worker| Some(worker.branch.as_str()) == last)
            .or(workers.first());
        self.worker = worker.map(|worker| worker.id.clone());
        self.remember();
        self.page = Page::Workers;
        self.threads_at = 0;
    }

    /// The repo's workers, in the order they were started: the tabs.
    pub fn workers(&self) -> Vec<&WorktreeInfo> {
        let mut workers: Vec<&WorktreeInfo> = self
            .feed
            .workers
            .iter()
            .filter(|worker| Some(&worker.repo) == self.repo.as_ref())
            .collect();
        workers.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        workers
    }

    /// The worker the TUI is on.
    pub fn worker(&self) -> Option<&WorktreeInfo> {
        let id = self.worker.as_ref()?;
        self.feed.workers.iter().find(|worker| worker.id == *id)
    }

    /// The worker's threads.
    pub fn threads(&self) -> Vec<&ThreadInfo> {
        let Some(worker) = self.worker() else {
            return Vec::new();
        };
        self.feed.threads_of(worker).collect()
    }

    /// The worker's threads as listed: ready, working, resolved (shown
    /// once opened), each under its heading.
    pub fn thread_rows(&self) -> Vec<ThreadRow<'_>> {
        group::rows(&self.threads(), self.worker(), self.show_resolved)
    }

    /// The thread a key acts on: the one you are in, else the one under
    /// the cursor in the list.
    pub fn thread(&self) -> Option<&ThreadInfo> {
        let id = match &self.page {
            Page::Reviews(page) => page.thread()?,
            Page::Steps(page) => match self.step_rows().get(page.at) {
                Some(StepRow::Message { thread, .. }) => return self.feed.thread(&thread.id),
                _ => return None,
            },
            Page::Changes(ChangesPage {
                open: Some(open), ..
            }) if open.view.thread_here().is_some() => {
                let (thread, _) = open.view.thread_here()?;
                &thread.id
            }
            Page::Thread(conversation)
            | Page::Changes(ChangesPage {
                of: DiffOf::Message(conversation),
                ..
            }) => &conversation.thread,
            Page::Threads => {
                return match self.thread_rows().get(self.threads_at) {
                    Some(ThreadRow::Thread(thread)) => Some(*thread),
                    _ => None,
                }
            }
            Page::Workers => return None,
            Page::Changes(_) => return None,
        };
        self.feed.thread(id)
    }

    /// The changes shown, if they are.
    pub fn changes(&self) -> Option<&ChangesPage> {
        match &self.page {
            Page::Changes(page) => Some(page),
            _ => None,
        }
    }

    /// Whether keys are text being typed: in the picker, or a branch.
    pub fn typing(&self) -> bool {
        self.picker.is_some() || self.new_work.as_ref().is_some_and(|w| w.branch.is_some())
    }

    /// A key while typing.
    pub fn type_key(&mut self, key: KeyEvent) -> Option<Outside> {
        if let Some(picker) = &mut self.picker {
            match key.code {
                KeyCode::Esc => self.picker = None,
                KeyCode::Enter => {
                    let chosen = picker.chosen(&self.feed.repos).map(|r| r.name.clone());
                    self.picker = None;
                    if let Some(repo) = chosen {
                        self.say(format!("on {repo}"));
                        self.go_to(Some(repo));
                    }
                }
                KeyCode::Down | KeyCode::Tab => picker.move_by(1, &self.feed.repos),
                KeyCode::Up | KeyCode::BackTab => picker.move_by(-1, &self.feed.repos),
                KeyCode::Backspace => picker.backspace(),
                KeyCode::Char(c) => picker.type_char(c),
                _ => {}
            }
            return None;
        }
        let work = self.new_work.as_mut()?;
        let branch = work.branch.as_mut()?;
        match key.code {
            KeyCode::Esc => work.branch = None,
            KeyCode::Backspace => {
                branch.pop();
            }
            KeyCode::Char(c) if !c.is_whitespace() => branch.push(c),
            KeyCode::Enter if branch.is_empty() => self.say("no branch name"),
            KeyCode::Enter => {
                let branch = branch.clone();
                work.branch = None;
                let done = work.start_task(branch)?;
                return self.finish(done);
            }
            _ => {}
        }
        None
    }

    /// Do what `action` asks: something for the loop to do off the
    /// screen, if it needs that.
    pub fn handle(&mut self, action: Action) -> Option<Outside> {
        // Throwing a review away is confirmed by X again, and nothing else.
        if action != Action::DiscardReview && mem::take(&mut self.discarding) {
            self.say("kept the review");
        }
        // So is ending a worker, by D again.
        if action != Action::Prune && self.pruning.take().is_some() {
            self.say("kept the worker");
        }
        if self.help {
            self.help = false;
            return None;
        }
        if self.new_work.is_some() {
            return self.new_work_key(action);
        }
        match action {
            Action::Quit => self.quit = true,
            Action::Help => self.help = true,
            Action::Repos => match self.feed.repos.is_empty() {
                true => self.say("no repos"),
                false => self.picker = Some(Picker::default()),
            },
            Action::NewWork => self.open_new_work(),
            Action::Session => return self.session(),
            Action::OpenPr => return self.open_pr(),
            Action::LookAtPr => self.look_at_pr(),
            Action::Leader => self.leader = true,
            Action::Tab => self.tab(),
            Action::Resolve => self.close(Outcome::Resolved),
            Action::Ignore => self.close(Outcome::Ignored),
            Action::Comment => return self.write(false),
            Action::Reply => return self.write(true),
            _ => self.page_key(action),
        }
        None
    }

    /// A key whose meaning is the page's.
    fn page_key(&mut self, action: Action) {
        let half = (self.diff_height / 2).max(1) as isize;
        let rows = match action {
            Action::Down => Some(1),
            Action::Up => Some(-1),
            Action::HalfPageDown => Some(half),
            Action::HalfPageUp => Some(-half),
            Action::Top => Some(isize::MIN / 2),
            Action::Bottom => Some(isize::MAX / 2),
            _ => None,
        };
        match (&mut self.page, rows) {
            (Page::Workers, Some(rows)) => self.move_worker(rows),
            (Page::Reviews(page), Some(rows)) => page.move_by(rows),
            (Page::Threads, Some(rows)) => {
                let last = self.thread_rows().len().saturating_sub(1);
                self.threads_at = self.threads_at.saturating_add_signed(rows).min(last);
            }
            (Page::Steps(_), Some(rows)) => {
                let last = self.last_step_row();
                if let Page::Steps(page) = &mut self.page {
                    page.at = page.at.saturating_add_signed(rows).min(last);
                }
            }
            (Page::Thread(conversation), Some(rows)) => conversation.move_by(rows),
            (Page::Changes(page), Some(rows)) => match &mut page.open {
                Some(open) => open.view.move_by(rows),
                None => page.changes.move_by(rows),
            },
            (_, None) => match action {
                Action::Open => self.open(),
                Action::Back => self.back(),
                Action::Select => {
                    if let Page::Changes(ChangesPage {
                        open: Some(open), ..
                    }) = &mut self.page
                    {
                        open.view.toggle_mark();
                    }
                }
                Action::Tree => {
                    if let Page::Changes(page) = &mut self.page {
                        if page.open.is_none() {
                            page.changes.toggle_tree();
                        }
                    }
                }
                Action::NextFile | Action::PrevFile => {
                    let back = action == Action::PrevFile;
                    self.next_file(back);
                }
                Action::Review => self.review(),
                Action::SendReview => self.send_review(),
                Action::DiscardReview => self.discard_review(),
                Action::Prune => self.prune(),
                Action::Update => self.update(),
                _ => {}
            },
        }
    }

    /// On the workers screen: the worker `by` away is the one keys act
    /// on (`o`, `P`, `enter`).
    fn move_worker(&mut self, by: isize) {
        let workers = self.workers();
        let Some(last) = workers.len().checked_sub(1) else {
            return;
        };
        let at = workers
            .iter()
            .position(|worker| Some(&worker.id) == self.worker.as_ref())
            .unwrap_or(0);
        let id = workers[at.saturating_add_signed(by).min(last)].id.clone();
        if self.worker.as_ref() != Some(&id) {
            self.threads_at = 0;
        }
        self.worker = Some(id);
        self.remember();
    }

    /// The key after the leader (`space`).
    pub fn leader_key(&mut self, key: KeyEvent) {
        self.leader = false;
        if key.code == KeyCode::Char('w') {
            self.page = Page::Workers;
        }
    }

    fn on_worker(&mut self, id: String) {
        self.back_to = None;
        if self.worker.as_ref() != Some(&id) {
            self.threads_at = 0;
            self.show_resolved = false;
        }
        self.worker = Some(id);
        self.page = Page::Threads;
        if self.threads_at == 0 {
            // On the first thread, not its heading.
            let rows = self.thread_rows();
            self.threads_at = rows
                .iter()
                .position(|row| matches!(row, ThreadRow::Thread(_)))
                .unwrap_or(0);
        }
        self.remember();
    }

    /// `enter`: into the thread under the cursor, or into the changes
    /// of the message under it.
    fn open(&mut self) {
        if let Page::Reviews(page) = &mut self.page {
            if page.open.is_none() {
                if !page.open_here() {
                    self.say("no reviews");
                }
                return;
            }
        }
        match &self.page {
            Page::Reviews(_) => {
                // A thread of the review: its conversation, back to here.
                let Some(thread) = self.thread().cloned() else {
                    return;
                };
                let conversation = Conversation::load(&self.client, &thread);
                let here = mem::replace(&mut self.page, Page::Thread(conversation));
                self.back_to = Some(here);
            }
            Page::Steps(page) => {
                if matches!(self.step_rows().get(page.at), Some(StepRow::Earlier)) {
                    return self.read_earlier_steps();
                }
                let Some(thread) = self.thread().cloned() else {
                    return;
                };
                let conversation = Conversation::load(&self.client, &thread);
                if let Err(error) = self.client.call(&ThreadSeen { thread: thread.id }) {
                    self.fail(error.to_string());
                }
                let here = mem::replace(&mut self.page, Page::Thread(conversation));
                self.back_to = Some(here);
                self.reread();
            }
            Page::Workers => match self.worker.clone() {
                Some(id) => self.on_worker(id),
                None => self.say("no workers"),
            },
            Page::Threads
                if matches!(
                    self.thread_rows().get(self.threads_at),
                    Some(ThreadRow::Heading(Group::Resolved, _))
                ) =>
            {
                self.show_resolved = !self.show_resolved;
            }
            Page::Threads => {
                self.back_to = None;
                let Some(thread) = self.thread().cloned() else {
                    return self.say("no thread here");
                };
                let conversation = Conversation::load(&self.client, &thread);
                if let Err(error) = self.client.call(&ThreadSeen { thread: thread.id }) {
                    self.fail(error.to_string());
                }
                self.page = Page::Thread(conversation);
                self.reread();
            }
            Page::Thread(conversation) => {
                let Some(step) = conversation.step().cloned() else {
                    return self.say("no snapshot");
                };
                let changes = Changes::new(step.to, step.from, &step.diff);
                // Nothing changed: nothing to open.
                if changes.files.is_empty() {
                    return;
                }
                let Page::Thread(conversation) = mem::replace(&mut self.page, Page::Threads) else {
                    return;
                };
                self.page = Page::Changes(ChangesPage::new(changes, DiffOf::Message(conversation)));
                // One file changed: straight into it.
                if let Page::Changes(page) = &self.page {
                    if page.changes.files.len() == 1 {
                        self.open_file(0);
                    }
                }
            }
            Page::Changes(page) if page.open.is_none() => {
                if let Some(index) = page.changes.file() {
                    return self.open_file(index);
                }
                if let Page::Changes(page) = &mut self.page {
                    if !page.changes.toggle_dir() {
                        self.say("no changes");
                    }
                }
            }
            Page::Changes(page) => {
                let Some(open) = page.open.as_ref() else {
                    return;
                };
                let Some((thread, message)) = open.view.thread_here() else {
                    return;
                };
                let (thread, message) = (thread.id.clone(), message);
                if let Page::Changes(page) = &mut self.page {
                    if let Some(open) = page.open.as_mut() {
                        if open.view.toggle_thread() {
                            return;
                        }
                    }
                }
                // On a message: the whole conversation, on it.
                let Some(thread) = self.feed.thread(&thread).cloned() else {
                    return;
                };
                let mut conversation = Conversation::load(&self.client, &thread);
                if let Some(message) = message {
                    conversation.at = message;
                }
                let here = mem::replace(&mut self.page, Page::Thread(conversation));
                self.back_to = Some(here);
            }
        }
    }

    /// Open file `index` of the changes shown.
    fn open_file(&mut self, index: usize) {
        let Page::Changes(page) = &mut self.page else {
            return;
        };
        let changes = &mut page.changes;
        let Some(file) = changes.files.get(index) else {
            return;
        };
        let view = DiffView::new(
            changes.to.clone(),
            changes.from.clone(),
            &file.text,
            &self.highlighter,
        );
        changes.point_at(index);
        page.open = Some(Box::new(FileView { file: index, view }));
        self.place_threads();
    }

    /// `]` `[`: the next file shown, or the one before.
    fn next_file(&mut self, back: bool) {
        let Page::Changes(page) = &mut self.page else {
            return;
        };
        let on = match &page.open {
            Some(open) => Some(open.file),
            None => page.changes.file(),
        };
        let beside = match on {
            Some(on) => page.changes.beside(on, back),
            None => page.changes.in_order().first().copied(),
        };
        let Some(index) = beside else {
            return self.say(if back {
                "the first file"
            } else {
                "the last file"
            });
        };
        match page.open.is_some() {
            true => self.open_file(index),
            false => page.changes.point_at(index),
        }
    }

    /// `tab`: a worker's threads, its steps, its changes, its reviews.
    fn tab(&mut self) {
        match &self.page {
            Page::Threads => self.open_steps(),
            // In a home there is no diff, and so no reviews of one.
            Page::Steps(_) if self.worker().is_some_and(|w| w.home_of.is_some()) => {
                self.page = Page::Threads;
            }
            Page::Steps(_) => self.open_worker_changes(),
            Page::Changes(ChangesPage {
                of: DiffOf::Worker, ..
            }) => {
                let Page::Changes(page) = mem::replace(&mut self.page, Page::Threads) else {
                    return;
                };
                self.left_changes = self.worker.clone().map(|id| (id, page));
                self.open_reviews();
            }
            Page::Reviews(_) => self.page = Page::Threads,
            _ => {}
        }
    }

    /// The worker's reviews tab, read now: where you were in it, if you
    /// are in it.
    fn open_reviews(&mut self) {
        let Some(worker) = self.worker().cloned() else {
            return self.say("no worker");
        };
        let read = self.client.call(&ReviewLs {
            repo: worker.repo.clone(),
            branch: worker.branch.clone(),
        });
        let reviews = match read {
            Ok(read) => read.reviews,
            Err(error) => return self.fail(error.to_string()),
        };
        let mut page = ReviewsPage::new(reviews);
        if let Page::Reviews(was) = &self.page {
            page.keep_place(was);
        }
        self.page = Page::Reviews(page);
    }

    /// `esc`: leave a selection, else go back up.
    fn back(&mut self) {
        if let Page::Changes(page) = &mut self.page {
            if let Some(open) = &mut page.open {
                if open.view.mark.take().is_none() {
                    page.open = None;
                }
                return;
            }
        }
        self.page = match mem::replace(&mut self.page, Page::Threads) {
            Page::Changes(ChangesPage {
                of: DiffOf::Message(conversation),
                ..
            }) => Page::Thread(conversation),
            Page::Changes(page) => {
                self.left_changes = self.worker.clone().map(|id| (id, page));
                Page::Threads
            }
            // An opened review closes; the reviews go back to the threads.
            Page::Reviews(mut page) if page.open.is_some() => {
                page.open = None;
                Page::Reviews(page)
            }
            Page::Reviews(_) | Page::Steps(_) => Page::Threads,
            Page::Threads | Page::Workers => Page::Workers,
            Page::Thread(_) => self.back_to.take().unwrap_or(Page::Threads),
        };
        // What was done while in a thread opened from the steps.
        if matches!(self.page, Page::Steps(_)) {
            self.read_steps();
        }
        self.place_threads();
    }

    /// `u`: look again.
    fn update(&mut self) {
        match &self.page {
            Page::Workers | Page::Threads => self.reread(),
            Page::Reviews(_) => self.open_reviews(),
            Page::Steps(_) => self.read_steps(),
            Page::Thread(_) => self.reload_conversation(),
            Page::Changes(ChangesPage {
                of: DiffOf::Worker, ..
            }) => self.open_worker_changes(),
            Page::Changes(_) => {}
        }
    }

    /// Read the thread you are in again, keeping your place.
    fn reload_conversation(&mut self) {
        let Some(thread) = self.thread().cloned() else {
            return;
        };
        let mut fresh = Conversation::load(&self.client, &thread);
        if let Page::Thread(was) = &self.page {
            fresh.at = was.at.min(fresh.places() - 1);
        }
        self.page = Page::Thread(fresh);
    }

    /// The worker's changes tab, from its base to now, from a new
    /// snapshot: where you were in it, if you have been.
    fn open_worker_changes(&mut self) {
        let Some(worker) = self.worker().cloned() else {
            return self.say("no worker");
        };
        if worker.path.is_none() {
            return self.say(format!("`{}` has no worktree yet", worker.branch));
        }
        let now = self.client.call(&WorktreeDiff {
            repo: worker.repo.clone(),
            branch: worker.branch.clone(),
            from: None,
            to: None,
        });
        let now = match now {
            Ok(now) => now,
            Err(error) => return self.fail(error.to_string()),
        };
        let was = match mem::replace(&mut self.page, Page::Threads) {
            Page::Changes(page) if matches!(page.of, DiffOf::Worker) => Some(page),
            other => {
                self.page = other;
                self.left_changes
                    .take()
                    .filter(|(id, _)| *id == worker.id)
                    .map(|(_, page)| page)
            }
        };
        let mut changes = Changes::new(now.to, now.from, &now.diff);
        if let Some(was) = &was {
            changes.keep_place(&was.changes);
        }
        self.page = Page::Changes(ChangesPage::new(changes, DiffOf::Worker));
        // The file that was open, open again where it was.
        if let Some(ChangesPage {
            changes: was,
            open: Some(open),
            ..
        }) = was
        {
            let path = &was.files[open.file].path;
            if let Some(index) = self.changes().and_then(|page| page.changes.index_of(path)) {
                self.open_file(index);
                if let Page::Changes(ChangesPage {
                    open: Some(now), ..
                }) = &mut self.page
                {
                    now.view.keep_place(&open.view);
                }
            }
        }
        self.find_review(&worker);
    }

    /// `c`: on the worker's threads, or on code (a file, lines), a new
    /// thread; in a thread, the next message. `r` (`quoting`): in a
    /// thread's changes, the next message in it, quoting the lines.
    fn write(&mut self, quoting: bool) -> Option<Outside> {
        if quoting
            && !matches!(
                self.changes().map(|page| &page.of),
                Some(DiffOf::Message(_))
            )
        {
            return None;
        }
        let worker = self.worker()?.clone();
        let held = match self.reviews.contains_key(&worker.id) {
            true => ", held in your review until you send it",
            false => "",
        };
        let on_worker = |anchor: Anchor, snapshot: String, code: String| {
            let on = match anchor {
                Anchor::Worker => "For".to_string(),
                _ => format!("On {anchor}, for"),
            };
            let heading = format!("{on} {}/{}{held}:", worker.repo, worker.branch);
            Outside::Write {
                template: Compose::template(&heading, &code),
                compose: Compose::Comment {
                    repo: worker.repo.clone(),
                    branch: worker.branch.clone(),
                    anchor,
                    snapshot,
                },
            }
        };
        match &self.page {
            Page::Reviews(page) if page.thread().is_some() => self.reply(None),
            // On a message among the steps: the next in its thread.
            Page::Steps(_) if self.thread().is_some() => self.reply(None),
            Page::Workers | Page::Threads | Page::Steps(_) | Page::Reviews(_) => {
                Some(on_worker(Anchor::Worker, String::new(), String::new()))
            }
            Page::Thread(_) => self.reply(None),
            Page::Changes(ChangesPage {
                changes,
                of,
                open: None,
                ..
            }) => {
                let Some(index) = changes.file() else {
                    self.say("on a folder");
                    return None;
                };
                let anchor = Anchor::File(changes.files[index].path.clone());
                let snapshot = changes.to.clone();
                match (of, quoting) {
                    (DiffOf::Message(_), true) => {
                        self.reply(Some((anchor, snapshot, String::new())))
                    }
                    _ => Some(on_worker(anchor, snapshot, String::new())),
                }
            }
            // In a thread shown under its lines: a reply in it.
            Page::Changes(ChangesPage {
                open: Some(open), ..
            }) if open.view.thread_here().is_some() => self.reply(None),
            Page::Changes(ChangesPage {
                open: Some(open), ..
            }) => {
                let view = &open.view;
                let picked = view.anchor().map(|anchor| {
                    let code: Vec<&str> = view.rows()[view.selection()]
                        .iter()
                        .filter(|row| row.is_line())
                        .map(|row| row.text.as_str())
                        .collect();
                    (anchor, view.snapshot.clone(), code.join("\n"))
                });
                let (anchor, snapshot, code) = match picked {
                    Ok(picked) => picked,
                    Err(error) => {
                        self.fail(error.to_string());
                        return None;
                    }
                };
                let worker_diff = matches!(self.changes().map(|p| &p.of), Some(DiffOf::Worker));
                if let Page::Changes(ChangesPage {
                    open: Some(open), ..
                }) = &mut self.page
                {
                    open.view.mark = None;
                }
                match quoting && !worker_diff {
                    true => self.reply(Some((anchor, snapshot, code))),
                    false => Some(on_worker(anchor, snapshot, code)),
                }
            }
        }
    }

    /// The next message in the thread you are in, quoting `quote`'s lines.
    fn reply(&mut self, quote: Option<(Anchor, String, String)>) -> Option<Outside> {
        let Some(thread) = self.thread().cloned() else {
            self.say("no thread here");
            return None;
        };
        let mut context = String::new();
        for message in &thread.messages {
            context.push_str(&format!("{}:\n{}\n\n", message.author, message.body));
        }
        let reopens = match thread.state {
            ThreadState::Resolved | ThreadState::Ignored => " (this reopens it)",
            _ => "",
        };
        let (heading, quote) = match quote {
            Some((anchor, snapshot, code)) => {
                context = format!("{code}\n\n{context}");
                (
                    format!("Reply on {anchor}, thread {}{reopens}:", thread.state),
                    Some((anchor, snapshot)),
                )
            }
            None => (format!("Reply, thread {}{reopens}:", thread.state), None),
        };
        Some(Outside::Write {
            template: Compose::template(&heading, &context),
            compose: Compose::Reply {
                thread: thread.id,
                quote,
            },
        })
    }

    /// What the editor gave back for `compose`. The draft's text is kept
    /// by the caller until this says it was sent.
    pub fn written(&mut self, compose: Compose, written: &str) -> Result<(), ClientError> {
        let Some(body) = Compose::body(written) else {
            self.say("nothing sent");
            return Ok(());
        };
        match compose {
            Compose::Comment {
                repo,
                branch,
                anchor,
                snapshot,
            } => {
                let thread = self.client.call(&ThreadComment {
                    repo,
                    branch,
                    body,
                    path: anchor.path().map(str::to_string),
                    lines: anchor.lines(),
                    snapshot: anchor.lines().map(|_| snapshot),
                })?;
                let on = match anchor {
                    Anchor::Worker => String::new(),
                    _ => format!("on {anchor}: "),
                };
                match thread.review {
                    Some(_) => self.say(format!("{on}held in your review")),
                    None => self.say(format!("{on}sent")),
                }
                self.reread();
            }
            Compose::Reply { thread, quote } => {
                let (path, lines, snapshot) = match &quote {
                    Some((anchor, snapshot)) => (
                        anchor.path().map(str::to_string),
                        anchor.lines(),
                        anchor.lines().map(|_| snapshot.clone()),
                    ),
                    None => (None, None, None),
                };
                self.client.call(&ThreadSay {
                    thread,
                    body,
                    path,
                    lines,
                    snapshot,
                })?;
                self.say("said");
                self.reread();
                // In the conversation, on what was just said; anywhere
                // else (a file's diff, a review) you stay where you are.
                if let Page::Thread(conversation) = &mut self.page {
                    conversation.at = conversation.steps.len().saturating_sub(1);
                }
            }
            Compose::FileIssue { project } => {
                let text = match IssueText::read(&body) {
                    Ok(text) => text,
                    Err(why) => {
                        self.fail(why);
                        return Ok(());
                    }
                };
                let filed = self.client.call(&IssueNew {
                    project: Some(project),
                    repo: None,
                    title: text.title,
                    description: text.description,
                    state: text.state,
                    rule: text.rule,
                    assignee: None,
                    labels: Vec::new(),
                    priority: None,
                    alternative: None,
                    blocked_by: Vec::new(),
                })?;
                self.say(match (filed.rule, filed.agent) {
                    (Some(rule), Some(agent)) => format!(
                        "filed {}: rule {rule} takes it, {agent} starts on it",
                        filed.identifier
                    ),
                    _ => format!("filed {}: nothing picks it up", filed.identifier),
                });
                self.open_new_work();
            }
            Compose::Spawn {
                repo,
                branch,
                agent,
                draft,
            } => {
                let spawn = WorkerSpawn {
                    repo,
                    branch: Some(branch),
                    prompt: Some(body),
                    agent,
                    pr_mode: Some(if draft { PrMode::Draft } else { PrMode::Ready }),
                    ..WorkerSpawn::default()
                };
                let worker = self.client.call(&spawn)?;
                self.started(&worker, "");
            }
        }
        if let Some(worker) = self.worker().cloned() {
            self.find_review(&worker);
        }
        Ok(())
    }

    fn close(&mut self, outcome: Outcome) {
        let Some(thread) = self.thread().map(|t| t.id.clone()) else {
            return self.say("no thread here");
        };
        let closed = self.client.call(&ThreadClose {
            thread,
            outcome,
            reason: None,
            commit: None,
        });
        match closed {
            Ok(thread) => {
                self.say(format!("thread {}", thread.state));
                self.reread();
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// `R`, on the worker's changes: start a review. Comments on the
    /// worker are held in it until it is sent (`s`) or thrown away (`X`).
    fn review(&mut self) {
        if !matches!(
            self.page,
            Page::Changes(ChangesPage {
                of: DiffOf::Worker,
                ..
            })
        ) {
            return;
        }
        let Some(worker) = self.worker().cloned() else {
            return;
        };
        if self.reviews.contains_key(&worker.id) {
            return self.say("a review is open");
        }
        let started = self.client.call(&ReviewStart {
            repo: worker.repo.clone(),
            branch: worker.branch.clone(),
        });
        match started {
            Ok(review) => {
                self.reviews.insert(worker.id.clone(), review);
                self.say("review started");
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// The worker's open review, by id, if it has one.
    fn open_review(&self) -> Option<(String, String)> {
        let worker = self.worker()?;
        let review = self.reviews.get(&worker.id)?;
        Some((worker.id.clone(), review.id.clone()))
    }

    /// `s`: send the worker's open review.
    fn send_review(&mut self) {
        let Some((worker, review)) = self.open_review() else {
            return self.say("no review open");
        };
        match self.client.call(&ReviewSend { review }) {
            Ok(sent) => {
                self.reviews.remove(&worker);
                self.say(match sent.threads.len() {
                    1 => "review sent: 1 comment".to_string(),
                    n => format!("review sent: {n} comments"),
                });
                self.reread();
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// `X`, twice: throw the worker's open review away, with what is held
    /// in it.
    fn discard_review(&mut self) {
        let Some((worker, review)) = self.open_review() else {
            return self.say("no review open");
        };
        if !self.discarding {
            self.discarding = true;
            // What is held in it now, not when it was last read.
            if let Some(info) = self.worker().cloned() {
                self.find_review(&info);
            }
            let held = self.reviews.get(&worker).map_or(0, |r| r.threads.len());
            let what = match held {
                0 => "the review".to_string(),
                1 => "the review and its 1 comment".to_string(),
                n => format!("the review and its {n} comments"),
            };
            return self.say(format!("X again throws away {what}"));
        }
        self.discarding = false;
        match self.client.call(&ReviewDiscard { review }) {
            Ok(_) => {
                self.reviews.remove(&worker);
                self.say("review thrown away");
                self.reread();
                self.place_threads();
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// `D`, twice, on the workers: end the worker under the cursor — its
    /// session and its worktree, uncommitted work and all. Its branch and
    /// its threads stay, and a home whatever worked in it.
    fn prune(&mut self) {
        if !matches!(self.page, Page::Workers) {
            return;
        }
        let Some(worker) = self.worker().cloned() else {
            return self.say("no workers");
        };
        if self.pruning.take().as_ref() != Some(&worker.id) {
            self.pruning = Some(worker.id);
            if worker.home_of.is_some() {
                return self.say(format!(
                    "D again ends {}: its session (the home and all in it, and its threads, stay)",
                    worker.branch
                ));
            }
            return self.say(format!(
                "D again ends {}: its session and worktree, uncommitted work and all \
                 (the branch and its threads stay)",
                worker.branch
            ));
        }
        let rm = WorktreeRm {
            repo: Some(worker.repo.clone()),
            path: None,
            branch: worker.branch.clone(),
            force: true,
        };
        match self.client.call(&rm) {
            Ok(_) => {
                self.say(format!("ended {}", worker.branch));
                // On the worker after it, else the one before.
                let workers = self.workers();
                let at = workers.iter().position(|w| w.id == worker.id);
                let next =
                    at.and_then(|at| workers.get(at + 1).or(workers.get(at.checked_sub(1)?)));
                self.worker = next.map(|w| w.id.clone());
                self.reread();
                self.remember();
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    fn find_review(&mut self, worker: &WorktreeInfo) {
        let found = self.client.call(&ReviewFind {
            repo: worker.repo.clone(),
            branch: worker.branch.clone(),
        });
        match found {
            Ok(found) => match found.review {
                Some(review) => {
                    self.reviews.insert(worker.id.clone(), review);
                }
                None => {
                    self.reviews.remove(&worker.id);
                }
            },
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// `f`: the worker's PR, looked at on GitHub now; what was new in it
    /// goes to its agent.
    fn look_at_pr(&mut self) {
        let Some(worker) = self.worker().cloned() else {
            return self.say("no worker");
        };
        let looked = self.client.call(&WorkerLook {
            repo: worker.repo.clone(),
            branch: worker.branch.clone(),
        });
        let looked = match looked {
            Ok(looked) => looked,
            Err(error) => return self.fail(error.to_string()),
        };
        let mut news = Vec::new();
        let count = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {many}"),
        };
        if looked.threads > 0 {
            news.push(count(looked.threads, "new thread", "new threads"));
        }
        if looked.comments > 0 {
            news.push(count(looked.comments, "new comment", "new comments"));
        }
        if looked.reports > 0 {
            news.push(count(
                looked.reports,
                "failing check or conflict",
                "failing checks or conflicts",
            ));
        }
        let said = match (
            looked.merged,
            worker.pr.is_some() || looked.found,
            news.is_empty(),
        ) {
            (true, _, _) => "its PR has merged: the worker is ended".to_string(),
            (_, false, _) => "no PR on GitHub for it yet".to_string(),
            (_, true, true) => "nothing new on its PR".to_string(),
            (_, true, false) => format!("from its PR: {}", news.join(", ")),
        };
        self.say(said);
        self.reread();
    }

    /// `P`: the worker's PR, in your browser.
    fn open_pr(&mut self) -> Option<Outside> {
        let worker = self.worker()?.clone();
        let Some(pr) = worker.pr else {
            self.say("no PR yet");
            return None;
        };
        Some(Outside::Browse {
            what: format!("PR #{}", pr.number),
            url: pr.url,
        })
    }

    /// `o`: how to open the worker's session, for the loop to run.
    fn session(&mut self) -> Option<Outside> {
        let worker = self.worker()?.clone();
        let opening = self.client.call(&WorkerOpen {
            repo: worker.repo,
            branch: worker.branch,
            in_tmux: env::var_os("TMUX").is_some_and(|v| !v.is_empty()),
        });
        match opening {
            Ok(opening) => Some(Outside::Run {
                command: opening.command,
                takes_terminal: opening.takes_terminal,
            }),
            Err(error) => {
                self.fail(error.to_string());
                None
            }
        }
    }

    /// `S`: the new-work screen for the repo, with its issues read now.
    fn open_new_work(&mut self) {
        let Some(repo) = self.repo.clone() else {
            return self.say("no repos");
        };
        let board = match self.client.call(&RepoIssues {
            repo: Some(repo.clone()),
            project: None,
        }) {
            Ok(board) => board,
            Err(error) => return self.fail(error.to_string()),
        };
        let listed = match self.client.call(&AgentLs {}) {
            Ok(listed) => listed.agents,
            Err(error) => return self.fail(error.to_string()),
        };
        let agents = listed.iter().map(|a| a.name.clone()).collect();
        let mut work = NewWork::new(repo, board, agents);
        work.models = listed
            .iter()
            .filter_map(|a| Some((a.name.clone(), a.model.clone()?)))
            .collect();
        work.default_agent = listed.iter().find(|a| a.default).map(|a| a.name.clone());
        self.new_work = Some(work);
    }

    /// A key on the new-work screen.
    fn new_work_key(&mut self, action: Action) -> Option<Outside> {
        // An issue with a worker on it is not started again: it opens.
        if action == Action::Open {
            if let Some(worker) = self.worker_on_pick() {
                self.new_work = None;
                if self.repo.as_ref() != Some(&worker.repo) {
                    self.go_to(Some(worker.repo.clone()));
                }
                self.on_worker(worker.id);
                return None;
            }
        }
        let work = self.new_work.as_mut()?;
        if work.wizard.is_some() {
            match action {
                Action::Down => work.wizard_move(1),
                Action::Up => work.wizard_move(-1),
                Action::Back => work.wizard_back(),
                Action::Open => {
                    let done = work.wizard_next()?;
                    return self.finish(done);
                }
                Action::Quit => self.quit = true,
                _ => {}
            }
            return None;
        }
        match action {
            Action::Quit => self.quit = true,
            Action::Help => self.help = true,
            Action::Back => self.new_work = None,
            Action::Down => work.move_by(1),
            Action::Up => work.move_by(-1),
            Action::HalfPageDown => work.move_by(10),
            Action::HalfPageUp => work.move_by(-10),
            Action::Top => work.move_by(isize::MIN / 2),
            Action::Bottom => work.move_by(isize::MAX / 2),
            Action::Agent => work.next_agent(),
            Action::Draft => work.draft = !work.draft,
            Action::Update | Action::NewWork => self.open_new_work(),
            Action::Open => match work.pick() {
                Pick::Task => work.branch = Some(String::new()),
                Pick::NewIssue => {
                    let chosen = work.start_issue()?;
                    return self.finish(Done::Issue(chosen));
                }
                Pick::Attach => self.start_attach(),
                Pick::Issue(issue) => {
                    let spawn = WorkerSpawn {
                        repo: work.repo.clone(),
                        issue: Some(issue.identifier.clone()),
                        agent: work.agent_for(&Pick::Issue(issue)),
                        pr_mode: work.draft.then_some(PrMode::Draft),
                        ..WorkerSpawn::default()
                    };
                    let issue = issue.identifier.clone();
                    match self.client.call(&spawn) {
                        Ok(worker) => self.started(&worker, &format!(" on {issue}")),
                        Err(error) => self.fail(error.to_string()),
                    }
                }
            },
            _ => {}
        }
        None
    }

    /// `enter` on attach: the repo's worktrees nit does not track, read
    /// now, with the sessions of the chosen agent's harness in each.
    fn start_attach(&mut self) {
        let Some(work) = self.new_work.as_mut() else {
            return;
        };
        let strays = self.client.call(&WorktreeStrays {
            repo: work.repo.clone(),
            agent: work.agent.clone(),
        });
        match strays {
            Ok(listed) if listed.strays.is_empty() => {
                let repo = work.repo.clone();
                self.say(format!("{repo} has no worktree nit does not track"));
            }
            Ok(listed) => work.start_attach(listed.strays),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// The wizard is `done`: an attach is made now; a task's prompt, or a
    /// new issue, goes to your editor.
    fn finish(&mut self, done: Done) -> Option<Outside> {
        let work = self.new_work.as_ref()?;
        let (path, session) = match done {
            Done::Task { branch, agent } => return Some(Self::task_editor(work, branch, agent)),
            Done::Issue(chosen) => return Some(Self::issue_editor(work, &chosen)),
            Done::Attach { path, session } => (path, session),
        };
        let attach = WorkerAttach {
            path,
            new: session.is_none(),
            session,
            agent: work.agent.clone(),
            pr_mode: work.draft.then_some(PrMode::Draft),
            ..WorkerAttach::default()
        };
        match self.client.call(&attach) {
            Ok(attached) => self.started(&attached.worker, ", attached"),
            Err(error) => self.fail(error.to_string()),
        }
        None
    }

    /// Your editor, for the prompt of a task on `branch`, for `agent`
    /// (empty: the repo's).
    fn task_editor(work: &NewWork, branch: String, agent: String) -> Outside {
        let agent = (!agent.is_empty()).then_some(agent);
        let heading = format!(
            "{}/{branch} · {}",
            work.repo,
            agent.as_deref().unwrap_or("the repo's agent")
        );
        Outside::Write {
            template: Compose::template(&heading, ""),
            compose: Compose::Spawn {
                repo: work.repo.clone(),
                branch,
                agent,
                draft: work.draft,
            },
        }
    }

    /// Your editor, for a new issue in the state and rule `chosen`.
    fn issue_editor(work: &NewWork, chosen: &Chosen) -> Outside {
        let states: Vec<&str> = work.board.states.iter().map(|s| s.as_str()).collect();
        let mut can_be = format!("state: {}", states.join(", "));
        can_be.push_str("\nrule: none");
        for rule in &work.board.rules {
            can_be.push_str(&format!(
                "\n      {} → {}: {}",
                rule.rule, rule.agent, rule.says
            ));
        }
        Outside::Write {
            template: Compose::issue_template(
                chosen,
                &format!("New issue · {}", work.repo),
                &can_be,
            ),
            compose: Compose::FileIssue {
                project: work.board.project.clone(),
            },
        }
    }

    /// The worker nit has on `issue` (`KRO-12`), in any repo, if one.
    pub fn worker_on(&self, issue: &str) -> Option<&WorktreeInfo> {
        self.feed
            .workers
            .iter()
            .find(|worker| worker.issue.as_deref() == Some(issue))
    }

    /// The worker on the issue under the cursor in new work, if it has
    /// one.
    fn worker_on_pick(&self) -> Option<WorktreeInfo> {
        let work = self.new_work.as_ref().filter(|w| w.wizard.is_none())?;
        let Pick::Issue(issue) = work.pick() else {
            return None;
        };
        self.worker_on(&issue.identifier).cloned()
    }

    /// On the worker just started, out of new work.
    fn started(&mut self, worker: &WorktreeInfo, on: &str) {
        self.new_work = None;
        self.say(format!("started {}/{}{on}", worker.repo, worker.branch));
        self.reread();
        self.on_worker(worker.id.clone());
    }

    /// Keep where it is, for the next time it opens.
    fn remember(&mut self) {
        let Some(repo) = self.repo.clone() else {
            return;
        };
        let branch = self.worker().map(|worker| worker.branch.clone());
        self.memory.on(&repo, branch.as_deref());
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.status = Status::new(text.into(), false);
    }

    pub fn fail(&mut self, text: impl Into<String>) {
        self.status = Status::new(text.into(), true);
    }
}

#[cfg(test)]
mod tests;
