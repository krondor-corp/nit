//! [`App`] — the TUI's state, and what each key does to it.
//!
//! Everything it shows is the daemon's: the [`Feed`] it is given about
//! once a second, and the snapshots it takes when you open a worker.
//! Everything it does is a procedure call. What has to happen off its
//! screen (your editor, a worker's session) it hands back as an
//! [`Outside`] for the loop to run.

mod anchor;
mod compose;
mod entry;
mod new_work;
mod outside;
mod picker;
mod view;

use std::collections::HashMap;
use std::env;
use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use nit_api::agents::AgentLs;
use nit_api::repos::RepoIssues;
use nit_api::reviews::{ReviewFind, ReviewInfo, ReviewSend, ReviewStart};
use nit_api::threads::{
    Outcome, ThreadClose, ThreadComment, ThreadFollowUp, ThreadInfo, ThreadRead, ThreadState,
};
use nit_api::workers::{WorkerOpen, WorkerSpawn};
use nit_api::worktrees::{WorktreeInfo, WorktreeSnapshot};

pub use anchor::{Anchor, AnchorError};
pub use compose::Compose;
pub use entry::Entry;
pub use new_work::{NewWork, Pick};
pub use outside::Outside;
pub use picker::Picker;
pub use view::WorkerView;

use crate::cli::client::{Client, ClientError};
use crate::tui::diff::RowKind;
use crate::tui::feed::Feed;
use crate::tui::highlight::Highlighter;
use crate::tui::keys::Action;
use crate::tui::last;

/// How a failed read of the feed starts, so a later good read clears it.
const UNREACHABLE: &str = "the daemon did not answer: ";

/// Which pane keys move in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    List,
    Diff,
}

/// The line at the bottom: what just happened, or what went wrong.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub text: String,
    pub failed: bool,
}

pub struct App {
    client: Client,
    highlighter: Highlighter,
    pub feed: Feed,
    /// The repo the TUI is on: only its inbox and workers are listed.
    /// None only when there are no repos.
    pub repo: Option<String>,
    /// Where the repo chosen is remembered, if anywhere.
    pub remember_in: Option<PathBuf>,
    /// Choosing the repo (`p`), while open.
    pub picker: Option<Picker>,
    /// The new-work screen (`S`), while open.
    pub new_work: Option<NewWork>,
    pub entries: Vec<Entry>,
    /// The list's cursor, into `entries`.
    pub at: usize,
    pub focus: Focus,
    /// Each worker you have opened, by id.
    pub views: HashMap<String, WorkerView>,
    /// Each opened worker's open review, by worker id.
    pub reviews: HashMap<String, ReviewInfo>,
    /// Which of the threads shown is the one acted on.
    pub pick: usize,
    /// The diff pane's height, as last drawn: what half a page is.
    pub diff_height: usize,
    pub status: Status,
    pub help: bool,
    pub quit: bool,
}

impl App {
    pub fn new(client: Client, feed: Feed) -> Self {
        let mut app = Self {
            client,
            highlighter: Highlighter::default(),
            feed: Feed::default(),
            repo: None,
            remember_in: None,
            picker: None,
            new_work: None,
            entries: Vec::new(),
            at: 0,
            focus: Focus::List,
            views: HashMap::new(),
            reviews: HashMap::new(),
            pick: 0,
            diff_height: 20,
            status: Status::default(),
            help: false,
            quit: false,
        };
        app.set_feed(feed);
        app
    }

    /// What the daemon said, read by the feed's thread.
    pub fn feed_in(&mut self, read: Result<Feed, String>) {
        match read {
            Ok(feed) => {
                if self.status.failed && self.status.text.starts_with(UNREACHABLE) {
                    self.status = Status::default();
                }
                self.set_feed(feed);
            }
            Err(error) => self.fail(format!("{UNREACHABLE}{error}")),
        }
    }

    /// Show `feed`, keeping the list's cursor on what it was on.
    fn set_feed(&mut self, feed: Feed) {
        let was = self.entries.get(self.at).cloned();
        self.feed = feed;
        self.entries = Entry::list(&self.feed, self.repo.as_deref());
        self.at = was
            .and_then(|was| self.entries.iter().position(|entry| *entry == was))
            .unwrap_or(self.at)
            .min(self.entries.len().saturating_sub(1));
    }

    /// The feed, read now: after you change something, so it shows at
    /// once.
    fn reread(&mut self) {
        match Feed::read(&self.client) {
            Ok(feed) => self.set_feed(feed),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Be on `repo`: list only its inbox and workers.
    pub fn go_to(&mut self, repo: Option<String>) {
        if repo != self.repo {
            self.at = 0;
            self.focus = Focus::List;
        }
        self.repo = repo;
        self.entries = Entry::list(&self.feed, self.repo.as_deref());
        self.at = self.at.min(self.entries.len().saturating_sub(1));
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
                        if let Some(dir) = &self.remember_in {
                            last::remember(&repo, dir);
                        }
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
            KeyCode::Enter if branch.is_empty() => self.say("name the branch first"),
            KeyCode::Enter => {
                let branch = branch.clone();
                work.branch = None;
                let agent = work.agent_for(&Pick::Task);
                let heading = format!(
                    "What the agent on {}/{branch} is to do ({}):",
                    work.repo,
                    agent.as_deref().unwrap_or("the repo's agent")
                );
                return Some(Outside::Write {
                    template: Compose::template(&heading, ""),
                    compose: Compose::Spawn {
                        repo: work.repo.clone(),
                        branch,
                        agent,
                    },
                });
            }
            _ => {}
        }
        None
    }

    /// `S`: the new-work screen for the repo, with its issues read now.
    fn open_new_work(&mut self) {
        let Some(repo) = self.repo.clone() else {
            return self.say("no repo: add one with `nit repo add`");
        };
        let board = match self.client.call(&RepoIssues { repo: repo.clone() }) {
            Ok(board) => board,
            Err(error) => return self.fail(error.to_string()),
        };
        let agents = match self.client.call(&AgentLs {}) {
            Ok(listed) => listed.agents.into_iter().map(|a| a.name).collect(),
            Err(error) => return self.fail(error.to_string()),
        };
        self.new_work = Some(NewWork::new(repo, board, agents));
    }

    /// A key on the new-work screen.
    fn new_work_key(&mut self, action: Action) {
        let Some(work) = self.new_work.as_mut() else {
            return;
        };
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
            Action::Update | Action::NewWork => self.open_new_work(),
            Action::Open => match work.pick() {
                Pick::Task => work.branch = Some(String::new()),
                Pick::Issue(issue) => {
                    let spawn = WorkerSpawn {
                        repo: work.repo.clone(),
                        issue: Some(issue.identifier.clone()),
                        agent: work.agent_for(&Pick::Issue(issue)),
                        ..WorkerSpawn::default()
                    };
                    let issue = issue.identifier.clone();
                    self.spawn(spawn, &issue);
                }
            },
            _ => self.say("on new work: enter starts it · a agent · esc back"),
        }
    }

    /// Start a worker on an issue.
    fn spawn(&mut self, spawn: WorkerSpawn, issue: &str) {
        match self.client.call(&spawn) {
            Ok(worker) => self.started(&worker, &format!(" on {issue}")),
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// Back to the list, on the worker just started.
    fn started(&mut self, worker: &WorktreeInfo, on: &str) {
        self.new_work = None;
        self.say(format!("started {}/{}{on}", worker.repo, worker.branch));
        self.reread();
        let id = Entry::Worker(worker.id.clone());
        if let Some(at) = self.entries.iter().position(|e| *e == id) {
            self.at = at;
            self.focus = Focus::List;
        }
    }

    pub fn entry(&self) -> Option<&Entry> {
        self.entries.get(self.at)
    }

    /// The worker the list's cursor is on, or whose thread it is on.
    pub fn worker(&self) -> Option<&WorktreeInfo> {
        match self.entry()? {
            Entry::Worker(id) | Entry::Stopped(id) => self.feed.worker(id),
            Entry::Thread(id) => {
                let thread = self.feed.thread(id)?;
                self.feed.worker(thread.worktree.as_deref()?)
            }
        }
    }

    /// The opened diff of the worker the list is on.
    pub fn view(&self) -> Option<&WorkerView> {
        self.views.get(&self.worker()?.id)
    }

    fn view_mut(&mut self) -> Option<&mut WorkerView> {
        let id = self.worker()?.id.clone();
        self.views.get_mut(&id)
    }

    /// The threads the bottom pane shows: the one the list is on, or
    /// those on the diff's cursor row.
    pub fn threads_here(&self) -> Vec<&ThreadInfo> {
        match (self.focus, self.entry()) {
            (Focus::List, Some(Entry::Thread(id))) => self.feed.thread(id).into_iter().collect(),
            (Focus::Diff, _) => {
                let (Some(worker), Some(view)) = (self.worker(), self.view()) else {
                    return Vec::new();
                };
                let row = &view.rows()[view.cursor];
                self.feed
                    .threads_of(worker)
                    .filter(|thread| view.is_on(row, thread))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The thread keys act on: of those shown, the one picked.
    pub fn thread(&self) -> Option<&ThreadInfo> {
        let here = self.threads_here();
        here.get(self.pick % here.len().max(1)).copied()
    }

    /// Do what `action` asks: something for the loop to do off the
    /// screen, if it needs that.
    pub fn handle(&mut self, action: Action) -> Option<Outside> {
        if self.help {
            self.help = false;
            return None;
        }
        if self.new_work.is_some() {
            self.new_work_key(action);
            return None;
        }
        match action {
            Action::Quit => self.quit = true,
            Action::Help => self.help = true,
            Action::SwitchPane => match self.focus {
                Focus::List if self.view().is_some() => self.focus = Focus::Diff,
                Focus::List => self.say("open a worker first (enter)"),
                Focus::Diff => self.focus = Focus::List,
            },
            Action::Down => self.move_by(1),
            Action::Up => self.move_by(-1),
            Action::HalfPageDown => self.move_by(self.half_page()),
            Action::HalfPageUp => self.move_by(-self.half_page()),
            Action::Top => self.move_by(isize::MIN / 2),
            Action::Bottom => self.move_by(isize::MAX / 2),
            Action::NextFile | Action::PrevFile => {
                let back = action == Action::PrevFile;
                self.seek(back, |view| {
                    view.seek(back, |row| matches!(row.kind, RowKind::File { .. }))
                });
            }
            Action::NextThread | Action::PrevThread => {
                let back = action == Action::PrevThread;
                let threads: Vec<ThreadInfo> = match self.worker() {
                    Some(worker) => self.feed.threads_of(worker).cloned().collect(),
                    None => Vec::new(),
                };
                self.seek(back, |view| view.seek_thread(back, &threads));
            }
            Action::Open => self.open(),
            Action::Back => match self.view_mut() {
                Some(view) if view.mark.is_some() => view.mark = None,
                _ => self.focus = Focus::List,
            },
            Action::Select => match (self.focus, self.view_mut()) {
                (Focus::Diff, Some(view)) => {
                    view.mark = match view.mark {
                        Some(_) => None,
                        None => Some(view.cursor),
                    }
                }
                _ => self.say("select lines in a worker's diff"),
            },
            Action::Comment => return self.comment(false),
            Action::CommentWorker => return self.comment(true),
            Action::Reply => return self.reply(),
            Action::Resolve => self.close(Outcome::Resolved),
            Action::Ignore => self.close(Outcome::Ignored),
            Action::MarkRead => {
                if let Some(thread) = self.thread().map(|t| t.id.clone()) {
                    let read = self.client.call(&ThreadRead { thread });
                    self.done(read.map(|_| "marked read".to_string()));
                }
            }
            Action::NextOfHere => self.pick += 1,
            Action::Review => self.review(),
            Action::Since => {
                let since = self
                    .view()
                    .map(|view| (!view.since).then(|| view.snapshot.clone()));
                match since {
                    Some(since) => self.load(since),
                    None => self.say("open a worker first (enter)"),
                }
            }
            Action::Update => {
                let since = self
                    .view()
                    .map(|view| view.since.then(|| view.from.clone()));
                match since {
                    Some(since) => self.load(since),
                    None => self.open(),
                }
            }
            Action::Session => return self.session(),
            Action::Repos => match self.feed.repos.is_empty() {
                true => self.say("no repos: add one with `nit repo add`"),
                false => self.picker = Some(Picker::default()),
            },
            Action::NewWork => self.open_new_work(),
            Action::Agent => self.say("which agent starts new work (S)"),
        }
        None
    }

    /// What the editor gave back for `compose`. The draft's text is kept
    /// by the caller until this says it was sent.
    pub fn written(&mut self, compose: Compose, written: &str) -> Result<(), ClientError> {
        let Some(body) = Compose::body(written) else {
            self.say("nothing written: nothing sent");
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
                match thread.review {
                    Some(_) => self.say(format!("on {anchor}: held in your review")),
                    None => self.say(format!("on {anchor}: sent")),
                }
            }
            Compose::FollowUp { thread } => {
                self.client.call(&ThreadFollowUp { thread, body })?;
                self.say("said: it goes back to the agent");
            }
            Compose::Spawn {
                repo,
                branch,
                agent,
            } => {
                let spawn = WorkerSpawn {
                    repo,
                    branch: Some(branch),
                    prompt: Some(body),
                    agent,
                    ..WorkerSpawn::default()
                };
                let worker = self.client.call(&spawn)?;
                self.started(&worker, "");
                return Ok(());
            }
        }
        self.reread();
        if let Some(worker) = self.worker().cloned() {
            self.find_review(&worker);
        }
        Ok(())
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.status = Status {
            text: text.into(),
            failed: false,
        };
    }

    pub fn fail(&mut self, text: impl Into<String>) {
        self.status = Status {
            text: text.into(),
            failed: true,
        };
    }

    fn done(&mut self, result: Result<String, ClientError>) {
        match result {
            Ok(said) => {
                self.say(said);
                self.reread();
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    fn half_page(&self) -> isize {
        (self.diff_height / 2).max(1) as isize
    }

    fn move_by(&mut self, rows: isize) {
        self.pick = 0;
        match self.focus {
            Focus::List => {
                let last = self.entries.len().saturating_sub(1);
                self.at = self.at.saturating_add_signed(rows).min(last);
            }
            Focus::Diff => {
                if let Some(view) = self.view_mut() {
                    view.move_by(rows);
                }
            }
        }
    }

    /// Move the diff's cursor by `to`, which says whether it found
    /// somewhere to go.
    fn seek(&mut self, back: bool, to: impl FnOnce(&mut WorkerView) -> bool) {
        self.pick = 0;
        if self.focus != Focus::Diff {
            return self.say("in a worker's diff (tab)");
        }
        let found = self.view_mut().map(to);
        if found == Some(false) {
            self.say(if back { "none before" } else { "none after" });
        }
    }

    /// Enter: open the worker under the list's cursor (a snapshot, if it
    /// has none yet), or go to the thread under it in its diff.
    fn open(&mut self) {
        if self.focus == Focus::Diff {
            return;
        }
        let Some(worker) = self.worker().cloned() else {
            return self.say("that thread's worker is gone; its thread is kept");
        };
        if worker.path.is_none() {
            return self.say(format!("`{}` has no worktree yet", worker.branch));
        }
        if !self.views.contains_key(&worker.id) {
            self.load(None);
        }
        if !self.views.contains_key(&worker.id) {
            return;
        }
        self.focus = Focus::Diff;
        if let Some(Entry::Thread(id)) = self.entry().cloned() {
            let row = self
                .feed
                .thread(&id)
                .and_then(|thread| self.views[&worker.id].row_of(thread));
            if let Some(view) = self.views.get_mut(&worker.id) {
                view.to(row.unwrap_or(0));
            }
            let read = self.client.call(&ThreadRead { thread: id });
            if let Err(error) = read {
                self.fail(error.to_string());
            }
            self.reread();
        }
    }

    /// Snapshot the list's worker and show its diff: from its base, or
    /// `since` an earlier snapshot.
    fn load(&mut self, since: Option<String>) {
        let Some(worker) = self.worker().cloned() else {
            return;
        };
        let snapshot = self.client.call(&WorktreeSnapshot {
            repo: worker.repo.clone(),
            branch: worker.branch.clone(),
            since: since.clone(),
        });
        let snapshot = match snapshot {
            Ok(snapshot) => snapshot,
            Err(error) => return self.fail(error.to_string()),
        };
        let mut view = WorkerView::new(&worker, snapshot, since.is_some(), &self.highlighter);
        if let Some(was) = self.views.get(&worker.id) {
            view.keep_place(was);
        }
        let files = view.diff.files();
        self.say(match since {
            Some(_) => format!("{files} files changed since the snapshot you were looking at"),
            None => format!("{files} files changed from {}", view.from),
        });
        self.views.insert(worker.id.clone(), view);
        self.find_review(&worker);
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

    /// `c` and `C`: write a comment on what is selected, or on the
    /// worker.
    fn comment(&mut self, on_worker: bool) -> Option<Outside> {
        let worker = self.worker()?.clone();
        let (anchor, snapshot, code) = match self.view().filter(|_| self.focus == Focus::Diff) {
            Some(view) if !on_worker => match view.anchor() {
                Ok(anchor) => {
                    let code: Vec<&str> = view.rows()[view.selection()]
                        .iter()
                        .filter(|row| row.is_line())
                        .map(|row| row.text.as_str())
                        .collect();
                    (anchor, view.snapshot.clone(), code.join("\n"))
                }
                Err(error) => {
                    self.fail(error.to_string());
                    return None;
                }
            },
            _ => (Anchor::Worker, String::new(), String::new()),
        };
        if let Some(view) = self.view_mut() {
            view.mark = None;
        }
        let held = match self.reviews.contains_key(&worker.id) {
            true => ", held in your review until you send it",
            false => "",
        };
        let heading = format!("On {anchor}, for {}/{}{held}:", worker.repo, worker.branch);
        Some(Outside::Write {
            template: Compose::template(&heading, &code),
            compose: Compose::Comment {
                repo: worker.repo,
                branch: worker.branch,
                anchor,
                snapshot,
            },
        })
    }

    /// `r`: say more in the thread shown.
    fn reply(&mut self) -> Option<Outside> {
        let Some(thread) = self.thread().cloned() else {
            self.say("no thread here");
            return None;
        };
        let mut context = String::new();
        if let Some(quote) = &thread.quote {
            context.push_str(quote);
            context.push_str("\n\n");
        }
        for message in &thread.messages {
            context.push_str(&format!("{}:\n{}\n\n", message.author, message.body));
        }
        let reopens = match thread.state {
            ThreadState::Resolved | ThreadState::Ignored => " (this reopens it)",
            _ => "",
        };
        Some(Outside::Write {
            template: Compose::template(&format!("Thread, {}{reopens}:", thread.state), &context),
            compose: Compose::FollowUp { thread: thread.id },
        })
    }

    fn close(&mut self, outcome: Outcome) {
        let Some(thread) = self.thread().map(|t| t.id.clone()) else {
            return self.say("no thread here");
        };
        let closed = self.client.call(&ThreadClose {
            thread,
            outcome,
            reason: None,
        });
        self.done(closed.map(|thread| format!("thread {}", thread.state)));
    }

    /// `R`: start a review of the worker, or send the one open.
    fn review(&mut self) {
        let Some(worker) = self.worker().cloned() else {
            return;
        };
        let open = self.reviews.get(&worker.id).map(|review| review.id.clone());
        let result = match open {
            None => self
                .client
                .call(&ReviewStart {
                    repo: worker.repo.clone(),
                    branch: worker.branch.clone(),
                })
                .map(|review| {
                    self.reviews.insert(worker.id.clone(), review);
                    "review started: comments are held in it until you send it (R)".to_string()
                }),
            Some(review) => self.client.call(&ReviewSend { review }).map(|review| {
                self.reviews.remove(&worker.id);
                match review.threads.len() {
                    1 => "review sent: 1 thread".to_string(),
                    n => format!("review sent: {n} threads"),
                }
            }),
        };
        self.done(result);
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
}

#[cfg(test)]
mod tests {
    use nit_api::pickup::PickupRepo;
    use ratatui::crossterm::event::KeyModifiers;
    use serde_json::json;

    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn typed(app: &mut App, text: &str) {
        for c in text.chars() {
            assert!(app.typing());
            app.type_key(key(KeyCode::Char(c)));
        }
    }

    /// On `app`, with `zim` too. Nothing is called: no daemon.
    fn app() -> App {
        let repo =
            |name: &str| json!({ "name": name, "path": format!("/code/{name}"), "created_at": "" });
        let feed = Feed {
            repos: serde_json::from_value(json!([repo("app"), repo("zim")])).unwrap(),
            ..Feed::default()
        };
        let mut app = App::new(Client::new("/nowhere".as_ref()), feed);
        app.go_to(Some("app".to_string()));
        app
    }

    #[test]
    fn p_then_a_name_then_enter_moves_the_tui_to_that_repo_and_esc_doesn_t() {
        let mut app = app();
        app.handle(Action::Repos);
        typed(&mut app, "zi");
        app.type_key(key(KeyCode::Esc));
        assert_eq!((app.repo.as_deref(), app.typing()), (Some("app"), false));

        app.handle(Action::Repos);
        typed(&mut app, "zi");
        app.type_key(key(KeyCode::Enter));
        assert_eq!((app.repo.as_deref(), app.typing()), (Some("zim"), false));
    }

    #[test]
    fn a_task_asks_for_its_branch_then_opens_your_editor_for_what_to_do() {
        let mut app = app();
        let board = PickupRepo {
            repo: "app".to_string(),
            error: None,
            issues: Vec::new(),
        };
        app.new_work = Some(NewWork::new("app".into(), board, vec!["opus".into()]));
        app.handle(Action::Agent);
        app.handle(Action::Open);
        app.type_key(key(KeyCode::Enter));
        assert_eq!(app.status.text, "name the branch first");
        typed(&mut app, "try/one");
        let outside = app.type_key(key(KeyCode::Enter));
        let Some(Outside::Write { compose, template }) = outside else {
            panic!("{outside:?}");
        };
        assert_eq!(
            compose,
            Compose::Spawn {
                repo: "app".into(),
                branch: "try/one".into(),
                agent: Some("opus".into()),
            }
        );
        assert!(template.contains("app/try/one"), "{template}");
        assert!(!app.typing());
        // Esc leaves the screen.
        app.handle(Action::Back);
        assert!(app.new_work.is_none());
    }
}
