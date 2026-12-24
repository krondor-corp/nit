//! The TUI drawn into a test terminal, from a canned feed, and read.

use nit_api::reviews::ReviewInfo;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use serde_json::json;

use super::*;
use crate::cli::client::Client;
use crate::tui::app::{
    Changes, ChangesPage, Conversation, Item, NewWork, Picker, ReviewsPage, Step, StepsPage,
};
use crate::tui::feed::{Feed, Update};
use crate::tui::keys::Action;

const DIFF: &str = "\
diff --git a/src/lib.rs b/src/lib.rs
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,2 +1,2 @@
 fn one() {}
-fn two() {}
+fn deux() {}
";

fn worker(id: &str, repo: &str, branch: &str, state: &str) -> serde_json::Value {
    json!({
        "id": id, "repo": repo, "branch": branch, "state": state, "activity": "working",
        "agent": "claude", "path": format!("/tmp/{branch}"),
        "created_at": format!("2026-11-30T0{}:00:00Z", id.len()), "updated_at": "",
    })
}

/// On `app`: worker `a` with an answered thread on line 2 of its diff and
/// a resolved one on the worker, and worker `b`; and in `zim`, a worker
/// that stopped.
fn app() -> App {
    let lines = json!({
        "id": "t1", "repo": "app", "branch": "a", "worktree": "w1",
        "path": "src/lib.rs", "lines": { "start": 2, "end": 2 }, "snapshot": "0123456789abcdef",
        "quote": "fn deux() {}", "state": "answered", "unread": true,
        "messages": [
            { "author": "you", "body": "why deux?", "snapshot": "s1",
              "created_at": "2026-11-24T10:00:00Z" },
            { "author": "agent", "body": "it is French", "snapshot": "s2",
              "created_at": "2026-11-24T10:01:00Z" },
            { "author": "you", "body": "call it two", "snapshot": "s3",
              "path": "src/lib.rs", "lines": { "start": 2, "end": 2 }, "quote": "fn deux() {}",
              "created_at": "2026-11-24T10:02:00Z" },
        ],
        "created_at": "", "updated_at": "2026-11-24T10:02:00Z",
    });
    let closed = json!({
        "id": "t2", "repo": "app", "branch": "a", "worktree": "w1", "state": "resolved",
        "unread": false, "created_at": "", "updated_at": "2026-11-24T11:00:00Z",
        "messages": [{ "author": "agent", "body": "done", "created_at": "" }],
    });
    let on_it = json!({
        "id": "t3", "repo": "app", "branch": "a", "worktree": "w1", "task": true,
        "state": "delivered", "agent_read_at": "2026-11-24T12:00:00Z", "unread": false,
        "messages": [{ "author": "you", "body": "add subtract", "created_at": "" }],
        "created_at": "", "updated_at": "2026-11-24T12:00:00Z",
    });
    let queued = json!({
        "id": "t4", "repo": "app", "branch": "a", "worktree": "w1", "path": "src/lib.rs",
        "state": "pending", "unread": false,
        "messages": [{ "author": "you", "body": "and negatives", "created_at": "" }],
        "created_at": "", "updated_at": "2026-11-24T13:00:00Z",
    });
    let stopped = worker("w33", "zim", "z", "exited");
    let repo =
        |name: &str| json!({ "name": name, "path": format!("/code/{name}"), "created_at": "" });
    let feed = Feed {
        repo: None,
        repos: serde_json::from_value(json!([repo("app"), repo("zim")])).unwrap(),
        workers: serde_json::from_value(json!([
            worker("w1", "app", "a", "running"),
            worker("w22", "app", "b", "running"),
            stopped.clone(),
        ]))
        .unwrap(),
        inbox: serde_json::from_value(json!({ "threads": [lines.clone()], "stopped": [stopped] }))
            .unwrap(),
        threads: serde_json::from_value(json!([closed, lines, on_it, queued])).unwrap(),
    };
    // Nothing is called: a client of no daemon will do.
    let mut app = App::new(Client::new("/nowhere".as_ref()), feed);
    app.go_to(Some("app".to_string()));
    app
}

/// The keys line, with nothing just said over it.
fn keys(app: &mut App) -> String {
    app.status = Default::default();
    screen(app).lines().last().unwrap_or_default().to_string()
}

fn screen(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let width = buffer.area.width as usize;
    let cells: Vec<&str> = buffer.content.iter().map(|cell| cell.symbol()).collect();
    cells
        .chunks(width)
        .map(|row| row.concat())
        .collect::<Vec<_>>()
        .join("\n")
}

fn step(from: &str, to: &str, diff: &str, summary: &str) -> Option<Step> {
    Some(Step {
        from: from.into(),
        to: to.into(),
        diff: diff.into(),
        summary: summary.into(),
    })
}

#[test]
fn it_opens_on_the_repo_s_workers_each_as_a_card() {
    let mut app = app();
    app.feed.workers[1].pr = Some(
        serde_json::from_value(json!({
            "number": 3, "url": "https://github.com/k/app/pull/3", "draft": true, "state": "open",
        }))
        .unwrap(),
    );
    app.feed.workers[1].last_commit = Some(
        serde_json::from_value(json!({
            "id": "abc1234def", "at": "2026-11-30T10:00:00Z", "subject": "add subtract",
        }))
        .unwrap(),
    );
    let shown = screen(&mut app);
    let top = shown.lines().next().unwrap();
    assert!(
        top.contains(" app ▾ p ") && top.contains("● 1 in other repos"),
        "{top}"
    );
    let line = |text: &str| {
        shown
            .lines()
            .find(|l| l.contains(text))
            .expect(&shown)
            .to_string()
    };
    // a: working on its task, a thread back with you, one queued.
    let (a, b) = (
        shown.find("● a ").expect(&shown),
        shown.find(" b ").expect(&shown),
    );
    assert!(a < b, "{shown}");
    assert!(line("working").contains("on task") && line("working").contains("no PR · ready"));
    assert!(line("1 ready").contains("1 queued") && line("1 ready").contains("no commits yet"));
    // b: its PR, and the last commit its branch added.
    assert!(shown.contains("PR #3 draft"), "{shown}");
    assert!(shown.contains("abc1234 add subtract · "), "{shown}");
    assert!(!shown.contains(" z "), "{shown}");
}

#[test]
fn a_worker_in_a_home_is_a_card_by_its_name_with_no_pr_or_commits_and_no_diff() {
    let mut app = app();
    let worker = &mut app.feed.workers[1];
    worker.branch = "kro-400".to_string();
    worker.home_of = Some("ada".to_string());
    let id = worker.id.clone();
    let shown = screen(&mut app);
    let at = shown.find(" kro-400 ").expect(&shown);
    let card: String = shown[at..].lines().take(3).collect();
    assert!(card.contains("in its profile's home"), "{shown}");
    assert!(!card.contains("PR") && !card.contains("commits"), "{shown}");
    // Its tabs are its threads and its steps: there is no diff.
    app.worker = Some(id);
    app.page = Page::Threads;
    let shown = screen(&mut app);
    assert!(shown.contains("kro-400 │ threads  steps ─"), "{shown}");
    app.page = Page::Steps(StepsPage::default());
    app.handle(Action::Tab);
    assert!(matches!(app.page, Page::Threads));
}

#[test]
fn a_worker_s_threads_are_ready_then_working_with_resolved_hidden_until_opened() {
    let mut app = app();
    app.page = Page::Threads;
    let shown = screen(&mut app);
    assert!(shown.lines().next().unwrap().contains("›  a"), "{shown}");
    let at = |text: &str| {
        shown
            .find(text)
            .unwrap_or_else(|| panic!("{text}: {shown}"))
    };
    let order = [
        at("ready"),
        at("● src/lib.rs:2"),
        at("working"),
        at("queued    src/lib.rs"),
        at("on it     task"),
        at("resolved · 1 ▸"),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{shown}");
    assert!(
        !shown.contains("● resolved"),
        "a resolved thread shown: {shown}"
    );
    // What it is on, and how much waits where.
    assert!(
        shown.contains("on it: task · queued 1 · ready 1"),
        "{shown}"
    );

    app.show_resolved = true;
    let shown = screen(&mut app);
    assert!(shown.contains("resolved · 1 ▾") && shown.contains("● resolved  "));
}

#[test]
fn a_thread_reads_as_its_messages_each_with_how_much_changed_since_the_one_before() {
    let mut app = app();
    app.page = Page::Thread(Conversation {
        thread: "t1".into(),
        at: 1,
        steps: vec![
            step("main", "s1", DIFF, "src/lib.rs +1 -1"),
            step("s1", "s2", "", "no changes"),
            step("s2", "s3", DIFF, "src/lib.rs +1 -1"),
        ],
        now: None,
    });
    let shown = screen(&mut app);
    assert!(shown.contains("src/lib.rs:2 · answered"), "{shown}");
    let first = shown.find("why deux?").expect(&shown);
    let answer = shown.find("▸ agent").expect(&shown);
    let quoted = shown.find("on src/lib.rs:2").expect(&shown);
    assert!(first < answer && answer < quoted, "{shown}");
    // How much changed since the message before, in its header; nothing
    // when nothing did.
    let header = |who: &str| {
        shown
            .lines()
            .find(|line| line.contains(who))
            .unwrap_or_default()
            .to_string()
    };
    assert!(
        header("you  Nov 24 10:00").contains("· src/lib.rs +1 -1"),
        "{shown}"
    );
    assert!(!header("▸ agent").contains('·'), "{shown}");
    assert!(
        header("you  Nov 24 10:02").contains("· src/lib.rs +1 -1"),
        "{shown}"
    );
    assert!(!shown.contains("changed by"), "{shown}");
    assert!(shown.contains("  now"), "{shown}");
}

#[test]
fn a_message_s_changes_are_its_files_and_one_changed_opens_straight_into_it() {
    let mut app = app();
    let conversation = Conversation {
        thread: "t1".into(),
        at: 1,
        steps: vec![None, step("s1", "s2", DIFF, "src/lib.rs +1 -1"), None],
        now: None,
    };
    app.page = Page::Changes(ChangesPage::new(
        Changes::new("s2".into(), "s1".into(), DIFF),
        DiffOf::Message(conversation),
    ));
    app.handle(Action::Open);
    let shown = screen(&mut app);
    assert!(shown.contains("src/lib.rs · 1 of 1"), "{shown}");
    assert!(shown.contains("what changed by agent's message"), "{shown}");
    assert!(shown.contains("fn deux() {}"), "{shown}");
    assert!(keys(&mut app).contains("c comment · r reply quoting it"));
}

#[test]
fn a_worker_s_steps_are_its_turns_with_what_was_said_in_them_and_the_running_one_last() {
    let mut app = app();
    let mut page = StepsPage::default();
    let step = |seq: i64, at: &str, fields: serde_json::Value| {
        let mut step = json!({ "seq": seq, "at": at });
        step.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        serde_json::from_value(step).unwrap()
    };
    let bash = |command: &str, status: &str| json!({ "kind": "tool", "tool": "Bash", "subject": command, "status": status });
    let now = chrono::Utc::now().to_rfc3339();
    page.timeline.newest(
        vec![
            step(
                1,
                "2026-11-24T09:59:00Z",
                json!({ "kind": "prompt", "subject": "add subtract" }),
            ),
            step(2, "2026-11-24T10:00:30Z", bash("make check", "ok")),
            step(3, "2026-11-24T10:01:30Z", bash("cargo test", "failed")),
            step(4, &now, bash("sleep 60", "running")),
        ],
        500,
    );
    app.page = Page::Steps(page);
    app.handle(Action::Bottom);
    let shown = screen(&mut app);
    let at = |text: &str| {
        shown
            .find(text)
            .unwrap_or_else(|| panic!("{text}: {shown}"))
    };
    let order = [
        at("▸ add subtract  Nov 24 09:59"),
        at("you on src/lib.rs:2: why deux?"),
        at("✓ Bash make check"),
        at("agent on src/lib.rs:2: it is French"),
        at("✗ Bash cargo test"),
        at("… Bash sleep 60 · "),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{shown}");
    assert!(keys(&mut app).contains("tab changes"));

    // What comes next is followed; on a message, its thread is replied in.
    app.hear(Update::Step {
        repo: "app".into(),
        branch: "a".into(),
        step: Box::new(step(5, &now, json!({ "kind": "waiting" }))),
    });
    let shown = screen(&mut app);
    assert!(shown.contains("· waiting on you"), "{shown}");
    app.handle(Action::Top);
    while app.thread().is_none() {
        app.handle(Action::Down);
    }
    assert!(keys(&mut app).contains("c reply"));
}

#[test]
fn the_steps_open_on_the_latest() {
    let mut app = app();
    app.page = Page::Threads;
    app.handle(Action::Tab);
    let last = app.step_rows().len() - 1;
    assert!(last > 0);
    assert!(matches!(&app.page, Page::Steps(page) if page.at == last));
}

/// The worker's changes tab, on [`DIFF`] at its snapshot.
fn worker_changes(app: &mut App) {
    app.page = Page::Changes(ChangesPage::new(
        Changes::new("0123456789abcdef".into(), "main".into(), DIFF),
        DiffOf::Worker,
    ));
}

#[test]
fn the_worker_s_changes_are_its_files_with_the_threads_on_each_as_a_list_or_a_tree() {
    let mut app = app();
    worker_changes(&mut app);
    let shown = screen(&mut app);
    assert!(shown.contains("a │ threads  steps  changes"), "{shown}");
    let row = shown
        .lines()
        .find(|l| l.contains("M src/lib.rs"))
        .expect(&shown);
    assert!(row.contains("+1 -1") && row.contains('●'), "{shown}");
    assert!(
        shown.contains("1 file +1 -1 · main → now · snapshot 0123456"),
        "{shown}"
    );
    assert!(keys(&mut app).contains("t tree"));

    app.handle(Action::Tree);
    let shown = screen(&mut app);
    assert!(shown.contains("▾ src/"), "{shown}");
    assert!(shown.contains("M lib.rs"), "{shown}");
}

#[test]
fn a_file_of_the_worker_s_changes_opens_on_its_own_marking_the_lines_a_thread_is_on() {
    let mut app = app();
    worker_changes(&mut app);
    app.handle(Action::Open);
    let shown = screen(&mut app);
    assert!(shown.contains("src/lib.rs · 1 of 1"), "{shown}");
    let marked = shown.lines().find(|line| line.contains("+ fn deux"));
    assert!(marked.is_some_and(|line| line.contains('●')), "{shown}");
    assert!(keys(&mut app).contains("esc files"));
    // The thread on line 2, whole, under it.
    let deux = shown.find("+ fn deux").expect(&shown);
    let head = shown
        .find("▾ ● answered · line 2 · 3 messages")
        .expect(&shown);
    let said = shown.find("│ agent: it is French").expect(&shown);
    assert!(deux < head && head < said, "{shown}");

    // On its heading, enter folds it to what was said last.
    let on_head = |app: &App| {
        let view = &app.changes().and_then(|p| p.open.as_ref()).unwrap().view;
        matches!(view.items().get(view.cursor), Some(Item::Head(_)))
            && view.thread_here().is_some_and(|(t, _)| t.id == "t1")
    };
    while !on_head(&app) {
        app.handle(Action::Down);
    }
    app.handle(Action::Open);
    let shown = screen(&mut app);
    assert!(
        shown.contains("▸ ● answered · line 2 · you: call it two"),
        "{shown}"
    );
    assert!(!shown.contains("it is French"), "{shown}");
    app.handle(Action::Back);
    assert!(screen(&mut app).contains("M src/lib.rs"));
}

#[test]
fn the_picker_lists_the_repos_that_match_what_was_typed_and_what_each_has_waiting() {
    let mut app = app();
    let mut picker = Picker::default();
    app.picker = Some(picker.clone());
    let shown = screen(&mut app);
    assert!(shown.contains("• app"), "{shown}");
    assert!(
        shown.contains("zim") && shown.contains("● 1 waiting"),
        "{shown}"
    );
    picker.type_char('z');
    app.picker = Some(picker);
    let shown = screen(&mut app);
    assert!(shown.contains("> z") && !shown.contains("• app"), "{shown}");
}

#[test]
fn new_work_offers_a_task_an_issue_and_an_attach_then_the_issues_pickup_would_start() {
    let mut app = app();
    let board = serde_json::from_value(json!({
        "project": "app", "repo": "app",
        "issues": [
            { "identifier": "KRO-1", "title": "add multiply", "state": "unstarted",
              "decision": "take", "rule": "1", "agent": "opus" },
            { "identifier": "KRO-2", "title": "refactor greet", "state": "unstarted",
              "decision": "blocked", "blocked_by": ["KRO-9"] },
            { "identifier": "KRO-3", "title": "someday", "state": "backlog",
              "decision": "not_unstarted" },
        ],
    }))
    .unwrap();
    app.new_work = Some(NewWork::new("app".into(), board, vec!["opus".into()]));
    let shown = screen(&mut app);
    assert!(shown.contains("new work · app ") && shown.contains("agent default · PR ready"));
    let task = shown.find("+ task").expect(&shown);
    let issue = shown.find("+ issue").expect(&shown);
    let attach = shown.find("+ attach").expect(&shown);
    let rule = shown.find("│ ───").expect(&shown);
    let first = shown.find("KRO-1").expect(&shown);
    assert!(
        task < issue && issue < attach && attach < rule && rule < first,
        "{shown}"
    );
    let line = |id: &str| shown.lines().find(|l| l.contains(id)).unwrap().to_string();
    assert!(
        line("KRO-1").contains("◆") && line("KRO-1").contains("rule 1 → opus"),
        "{shown}"
    );
    assert!(line("KRO-2").contains("blocked by KRO-9") && !line("KRO-2").contains("◆"));
    assert!(line("KRO-3").contains("backlog") && !line("KRO-3").contains("◆"));
    app.new_work.as_mut().unwrap().branch = Some("try/one".into());
    assert!(screen(&mut app).contains("branch: try/one"));
}

#[test]
fn new_work_shows_which_issues_are_in_progress_and_what_their_workers_are_doing() {
    let mut app = app();
    app.feed.workers[0].issue = Some("KRO-4".into());
    let board = serde_json::from_value(json!({
        "project": "app", "repo": "app",
        "issues": [
            { "identifier": "KRO-4", "title": "being worked on", "state": "started",
              "decision": "tracked", "branch": "a" },
            { "identifier": "KRO-5", "title": "started by hand", "state": "started",
              "decision": "not_unstarted" },
        ],
    }))
    .unwrap();
    app.new_work = Some(NewWork::new("app".into(), board, vec!["opus".into()]));
    let shown = screen(&mut app);
    let line = |id: &str| shown.lines().find(|l| l.contains(id)).unwrap().to_string();
    assert!(
        line("KRO-4").contains("● KRO-4") && line("KRO-4").contains("working in a"),
        "{shown}"
    );
    assert!(line("KRO-5").contains("started") && !line("KRO-5").contains("●"));
    assert!(keys(&mut app).contains("enter start or open"));
}

#[test]
fn what_was_just_said_has_the_line_to_itself_and_the_keys_come_back_after() {
    let mut app = app();
    app.page = Page::Threads;
    let said = "the review has nothing in it yet: comment first, or leave it open";
    app.fail(said);
    let shown = screen(&mut app);
    let last = shown.lines().last().unwrap();
    assert!(last.contains(said) && !last.contains("? help"), "{shown}");
    assert!(keys(&mut app).contains("? help"));
}

#[test]
fn a_worker_s_reviews_say_how_many_comments_and_where_they_are_and_open_to_their_threads() {
    let mut app = app();
    let review: ReviewInfo = serde_json::from_value(json!({
        "id": "r1", "repo": "app", "branch": "a", "state": "sent", "threads": ["t1"],
        "created_at": "2026-11-24T05:00:00Z", "sent_at": "2026-11-24T05:00:00Z",
    }))
    .unwrap();
    app.page = Page::Reviews(ReviewsPage::new(vec![review]));
    let shown = screen(&mut app);
    assert!(
        shown.contains("a │ threads  steps  changes  reviews"),
        "{shown}"
    );
    let row = shown.lines().find(|l| l.contains("● sent")).expect(&shown);
    assert!(row.contains("1 comment · 1 ready"), "{shown}");

    app.handle(Action::Open);
    let shown = screen(&mut app);
    assert!(shown.contains("review sent"), "{shown}");
    assert!(shown.contains("call it two"), "{shown}");
    assert!(keys(&mut app).contains("esc reviews"));
    app.handle(Action::Back);
    assert!(screen(&mut app).contains("● sent"));
}

#[test]
fn a_new_issue_s_wizard_shows_the_team_s_states_then_the_rules_and_none() {
    let mut app = app();
    let board = serde_json::from_value(json!({
        "project": "app", "repo": "app", "issues": [],
        "rules": [{ "rule": "1", "agent": "opus", "draft": false, "says": "any issue", "alternatives": 0 }],
        "states": ["backlog", "unstarted"],
    }))
    .unwrap();
    app.new_work = Some(NewWork::new("app".into(), board, vec!["opus".into()]));
    app.handle(Action::Down);
    app.handle(Action::Open);
    let shown = screen(&mut app);
    assert!(shown.contains("new issue · app · state"), "{shown}");
    assert!(
        shown.contains("backlog") && shown.contains("unstarted"),
        "{shown}"
    );
    app.handle(Action::Open);
    let shown = screen(&mut app);
    assert!(shown.contains("new issue · app · rule"), "{shown}");
    assert!(
        shown.contains("◆ rule 1 → opus") && shown.contains("any issue"),
        "{shown}"
    );
    assert!(shown.contains("no rule"), "{shown}");
}

#[test]
fn a_task_s_wizard_shows_the_agents_with_their_models_and_the_default() {
    let mut app = app();
    let board =
        serde_json::from_value(json!({ "project": "app", "repo": "app", "issues": [] })).unwrap();
    let mut work = NewWork::new("app".into(), board, vec!["opus".into(), "haiku".into()]);
    work.models = vec![("opus".into(), "claude-opus-5-5".into())];
    work.default_agent = Some("haiku".into());
    work.start_task("try/one".into());
    app.new_work = Some(work);
    let shown = screen(&mut app);
    assert!(shown.contains("new task · app/try/one · agent"), "{shown}");
    let line = |name: &str| {
        shown
            .lines()
            .find(|l| l.contains(name))
            .unwrap()
            .to_string()
    };
    assert!(line("opus").contains("claude-opus-5-5"), "{shown}");
    assert!(line("haiku").contains("default"), "{shown}");
}

#[test]
fn an_attach_shows_the_worktrees_nit_does_not_track_then_the_sessions_in_one_and_a_new_one() {
    let mut app = app();
    let board =
        serde_json::from_value(json!({ "project": "app", "repo": "app", "issues": [] })).unwrap();
    let mut work = NewWork::new("app".into(), board, vec!["opus".into()]);
    work.start_attach(
        serde_json::from_value(json!([
            { "path": "/code/wip", "branch": "wip", "head": "0123abcd", "running": "claude (pid 7)",
              "sessions": [
                { "id": "s2", "written_at": "2026-12-22T10:00:00Z", "first_prompt": "fix the login", "copied": true },
                { "id": "s1", "written_at": "2026-12-21T09:30:00Z", "first_prompt": "rename two" },
              ] },
            { "path": "/code/quiet", "branch": "quiet", "head": "4567abcd", "sessions": [] },
        ]))
        .unwrap(),
    );
    app.new_work = Some(work);
    let shown = screen(&mut app);
    assert!(shown.contains("attach · app · worktree"), "{shown}");
    let line = |shown: &str, text: &str| {
        shown
            .lines()
            .find(|l| l.contains(text))
            .expect(shown)
            .to_string()
    };
    let wip = line(&shown, "wip");
    assert!(wip.contains("2 sessions · Dec 22 10:00"), "{shown}");
    assert!(wip.contains("claude (pid 7) running"), "{shown}");
    assert!(line(&shown, "quiet").contains("no session"), "{shown}");

    app.handle(Action::Open);
    let shown = screen(&mut app);
    assert!(shown.contains("attach · app/wip · session"), "{shown}");
    let login = line(&shown, "fix the login");
    assert!(
        login.contains("Dec 22 10:00") && login.contains("from your own config"),
        "{shown}"
    );
    assert!(!line(&shown, "rename two").contains("from your own"));
    assert!(shown.contains("+ new session"), "{shown}");
}
