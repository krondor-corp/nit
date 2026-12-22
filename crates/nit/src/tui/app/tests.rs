//! What keys do to the app, with no daemon: nothing here calls one.

use nit_api::pickup::PickupProject;
use nit_api::worktrees::PrInfo;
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

fn worker(id: &str, repo: &str, branch: &str, created: &str) -> serde_json::Value {
    json!({
        "id": id, "repo": repo, "branch": branch, "state": "running", "activity": "idle",
        "path": format!("/tmp/{branch}"), "created_at": created, "updated_at": created,
    })
}

/// On `app`, which has two workers, with a thread on the first; and
/// `zim`, with one.
fn app() -> App {
    let repo =
        |name: &str| json!({ "name": name, "path": format!("/code/{name}"), "created_at": "" });
    let thread = json!({
        "id": "t1", "repo": "app", "branch": "one", "worktree": "w1", "state": "answered",
        "unread": true, "created_at": "", "updated_at": "",
        "messages": [{ "author": "you", "body": "why?", "created_at": "" }],
    });
    let feed = Feed {
        repo: None,
        repos: serde_json::from_value(json!([repo("app"), repo("zim")])).unwrap(),
        workers: serde_json::from_value(json!([
            worker("w2", "app", "two", "2026-11-30T10:00:00Z"),
            worker("w1", "app", "one", "2026-11-30T09:00:00Z"),
            worker("w3", "zim", "z", "2026-11-30T08:00:00Z"),
        ]))
        .unwrap(),
        threads: vec![serde_json::from_value(thread).unwrap()],
        ..Feed::default()
    };
    let mut app = App::new(Client::new("/nowhere".as_ref()), feed);
    app.go_to(Some("app".to_string()));
    app
}

#[test]
fn it_opens_on_the_workers_and_esc_and_space_w_come_back_to_them() {
    let mut app = app();
    assert!(matches!(app.page, Page::Workers));
    let branches: Vec<&str> = app.workers().iter().map(|w| w.branch.as_str()).collect();
    assert_eq!(branches, ["one", "two"]);
    assert_eq!(app.worker().unwrap().branch, "one");
    app.handle(Action::Down);
    assert_eq!(app.worker().unwrap().branch, "two");
    app.handle(Action::Down);
    assert_eq!(app.worker().unwrap().branch, "two", "past the last");
    app.handle(Action::Up);

    app.handle(Action::Open);
    assert!(matches!(app.page, Page::Threads));
    assert_eq!(app.threads().len(), 1);
    app.handle(Action::Back);
    assert!(matches!(app.page, Page::Workers));

    // Deep in a thread, the leader and `w` are the way back.
    app.handle(Action::Open);
    app.page = Page::Thread(Conversation {
        thread: "t1".into(),
        at: 0,
        steps: vec![None],
        now: None,
    });
    app.handle(Action::Leader);
    assert!(app.leader);
    app.leader_key(key(KeyCode::Char('w')));
    assert!(matches!(app.page, Page::Workers) && !app.leader);
}

#[test]
fn c_on_the_threads_of_a_worker_starts_a_thread_on_it() {
    let mut app = app();
    let Some(Outside::Write { compose, .. }) = app.handle(Action::Comment) else {
        panic!("no editor");
    };
    assert!(matches!(
        compose,
        Compose::Comment { anchor: Anchor::Worker, ref branch, .. } if branch == "one"
    ));
}

#[test]
fn c_inside_a_thread_is_its_next_message_and_on_a_message_s_lines_quotes_them() {
    let mut app = app();
    app.page = Page::Thread(Conversation {
        thread: "t1".into(),
        at: 0,
        steps: vec![None],
        now: None,
    });
    let Some(Outside::Write { compose, .. }) = app.handle(Action::Comment) else {
        panic!("no editor");
    };
    assert_eq!(
        compose,
        Compose::Reply {
            thread: "t1".into(),
            quote: None
        }
    );

    let diff = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-x\n+y\n";
    let conversation = Conversation {
        thread: "t1".into(),
        at: 0,
        steps: vec![None],
        now: None,
    };
    app.page = Page::Changes(ChangesPage::new(
        Changes::new("s2".into(), "s1".into(), diff),
        DiffOf::Message(conversation),
    ));
    app.handle(Action::Open);
    let Page::Changes(ChangesPage {
        open: Some(open), ..
    }) = &mut app.page
    else {
        panic!("the file is not open");
    };
    open.view.to(3);
    // c on the lines: a thread of their own.
    let Some(Outside::Write { compose, .. }) = app.handle(Action::Comment) else {
        panic!("no editor");
    };
    assert!(
        matches!(
            &compose,
            Compose::Comment { anchor: Anchor::Lines { path, .. }, snapshot, .. }
                if path == "a.rs" && snapshot == "s2"
        ),
        "{compose:?}"
    );
    // r: the next message in the thread they came from, quoting them.
    let Some(Outside::Write { compose, .. }) = app.handle(Action::Reply) else {
        panic!("no editor");
    };
    assert_eq!(
        compose,
        Compose::Reply {
            thread: "t1".into(),
            quote: Some((
                Anchor::Lines {
                    path: "a.rs".into(),
                    lines: nit_api::threads::Lines { start: 1, end: 1 }
                },
                "s2".into()
            )),
        }
    );
    // Esc closes the file, then goes back to the conversation, not the
    // list.
    app.handle(Action::Back);
    assert!(matches!(
        app.page,
        Page::Changes(ChangesPage { open: None, .. })
    ));
    app.handle(Action::Back);
    assert!(matches!(app.page, Page::Thread(_)));
    app.handle(Action::Back);
    assert!(matches!(app.page, Page::Threads));
}

#[test]
fn p_then_a_name_then_enter_moves_the_tui_to_that_repo_and_its_first_worker() {
    let mut app = app();
    app.handle(Action::Repos);
    typed(&mut app, "zi");
    app.type_key(key(KeyCode::Esc));
    assert_eq!((app.repo.as_deref(), app.typing()), (Some("app"), false));

    app.handle(Action::Repos);
    typed(&mut app, "zi");
    app.type_key(key(KeyCode::Enter));
    assert_eq!(app.repo.as_deref(), Some("zim"));
    assert_eq!(app.worker().unwrap().branch, "z");
}

#[test]
fn a_task_asks_for_its_branch_then_its_agent_then_opens_your_editor_for_what_to_do() {
    let mut app = app();
    let board = PickupProject {
        project: "app".to_string(),
        repo: Some("app".to_string()),
        away: None,
        error: None,
        issues: Vec::new(),
        rules: Vec::new(),
        states: Vec::new(),
    };
    app.new_work = Some(NewWork::new(
        "app".into(),
        board,
        vec!["opus".into(), "sonnet".into()],
    ));
    app.handle(Action::Open);
    // With no name yet it stays on the branch.
    assert!(app.type_key(key(KeyCode::Enter)).is_none());
    assert!(app.typing() && !app.status.text.is_empty());
    typed(&mut app, "try/one");
    // Then its agent.
    assert!(app.type_key(key(KeyCode::Enter)).is_none());
    let outside = app.handle(Action::Open);
    let Some(Outside::Write { compose, template }) = outside else {
        panic!("{outside:?}");
    };
    assert_eq!(
        compose,
        Compose::Spawn {
            repo: "app".into(),
            branch: "try/one".into(),
            agent: Some("opus".into()),
            draft: false,
        }
    );
    assert!(template.contains("app/try/one"), "{template}");
    assert!(!app.typing());
    app.handle(Action::Back);
    assert!(app.new_work.is_none());
}

#[test]
fn back_on_a_repo_it_is_on_the_worker_it_was_last_on_there() {
    let mut app = app();
    app.handle(Action::Down);
    assert_eq!(app.worker().unwrap().branch, "two");
    app.go_to(Some("zim".to_string()));
    assert_eq!(app.worker().unwrap().branch, "z");
    app.go_to(Some("app".to_string()));
    assert_eq!(app.worker().unwrap().branch, "two");
}

#[test]
fn p_opens_the_worker_s_pr_once_nit_has_found_one() {
    let mut app = app();
    assert!(app.handle(Action::OpenPr).is_none());
    assert!(!app.status.text.is_empty(), "it says there is none");
    let url = "https://github.com/k/app/pull/3";
    app.feed.workers[1].pr = Some(PrInfo {
        number: 3,
        url: url.to_string(),
        draft: false,
        state: "open".to_string(),
    });
    let Some(Outside::Browse { what, url: opened }) = app.handle(Action::OpenPr) else {
        panic!("not opened");
    };
    assert_eq!(opened, url);
    assert_eq!(what, "PR #3");
}

#[test]
fn tab_leaves_a_worker_s_changes_for_its_threads_and_esc_closes_a_file_before_leaving() {
    let mut app = app();
    let diff = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-x\n+y\n\
                diff --git a/b.rs b/b.rs\n--- a/b.rs\n+++ b/b.rs\n@@ -1 +1 @@\n-x\n+y\n";
    app.page = Page::Changes(ChangesPage::new(
        Changes::new("s".into(), "main".into(), diff),
        DiffOf::Worker,
    ));
    app.handle(Action::Open);
    app.handle(Action::NextFile);
    let Page::Changes(page) = &app.page else {
        panic!("not on changes");
    };
    assert_eq!(page.open.as_ref().map(|open| open.file), Some(1));
    assert_eq!(
        page.changes.file(),
        Some(1),
        "the list follows the file open"
    );

    app.handle(Action::Back);
    assert!(matches!(
        app.page,
        Page::Changes(ChangesPage { open: None, .. })
    ));
    app.handle(Action::Tab);
    assert!(matches!(app.page, Page::Threads));
}

#[test]
fn what_just_happened_is_shown_for_a_few_seconds_and_what_went_wrong_for_longer() {
    let mut app = app();
    app.say("opened");
    let now = app.status.at.unwrap();
    assert_eq!(app.status.shown(now), "opened");
    assert_eq!(app.status.shown(now + Duration::from_secs(5)), "");
    app.fail("no");
    let now = app.status.at.unwrap();
    assert_eq!(app.status.shown(now + Duration::from_secs(5)), "no");
    assert_eq!(app.status.shown(now + Duration::from_secs(9)), "");
}

#[test]
fn a_message_that_changed_nothing_does_not_open() {
    let mut app = app();
    let none = Step {
        from: "s1".into(),
        to: "s2".into(),
        diff: String::new(),
        summary: "no changes".into(),
    };
    app.page = Page::Thread(Conversation {
        thread: "t1".into(),
        at: 0,
        steps: vec![Some(none)],
        now: None,
    });
    app.handle(Action::Open);
    assert!(matches!(app.page, Page::Thread(_)));
}

#[test]
fn a_review_is_thrown_away_only_by_x_twice_and_any_other_key_keeps_it() {
    let mut app = app();
    app.page = Page::Threads;
    let worker = app.worker().unwrap().id.clone();
    let review: ReviewInfo = serde_json::from_value(json!({
        "id": "r1", "repo": "app", "branch": "a", "state": "open", "threads": ["t9"],
        "created_at": "",
    }))
    .unwrap();
    app.reviews.insert(worker.clone(), review);

    app.handle(Action::DiscardReview);
    assert!(app.discarding);
    app.handle(Action::Down);
    assert!(!app.discarding);
    assert_eq!(app.status.text, "kept the review");
    assert!(app.reviews.contains_key(&worker));
}

#[test]
fn a_new_issue_asks_its_state_and_rule_then_opens_your_editor_on_its_header() {
    let mut app = app();
    let board: PickupProject = serde_json::from_value(json!({
        "project": "app", "repo": "app", "issues": [],
        "rules": [{ "rule": "1", "agent": "opus", "draft": false, "says": "bot", "alternatives": 0 }],
        "states": ["backlog", "unstarted"],
    }))
    .unwrap();
    app.new_work = Some(NewWork::new("app".into(), board, vec!["opus".into()]));
    app.handle(Action::Down);
    assert!(app.handle(Action::Open).is_none(), "state first");
    assert!(
        app.handle(Action::Open).is_none(),
        "unstarted: then its rule"
    );
    let outside = app.handle(Action::Open);
    let Some(Outside::Write { compose, template }) = outside else {
        panic!("{outside:?}");
    };
    assert_eq!(
        compose,
        Compose::FileIssue {
            project: "app".into()
        }
    );
    assert!(
        template.starts_with("---\ntitle: \nstate: unstarted\nrule: 1\n---"),
        "{template}"
    );
    assert!(template.contains("1 → opus: bot"), "{template}");
}

#[test]
fn enter_on_an_issue_a_worker_is_on_opens_that_worker_in_its_repo() {
    let mut app = app();
    app.feed.workers[2].issue = Some("KRO-7".into());
    let board: PickupProject = serde_json::from_value(json!({
        "project": "app",
        "repo": "app",
        "issues": [{ "identifier": "KRO-7", "title": "", "state": "started",
                     "decision": "tracked", "branch": "z" }],
    }))
    .unwrap();
    app.new_work = Some(NewWork::new("app".into(), board, vec!["opus".into()]));
    app.handle(Action::Bottom);
    assert!(app.handle(Action::Open).is_none());
    assert!(app.new_work.is_none());
    assert!(matches!(app.page, Page::Threads));
    assert_eq!(app.repo.as_deref(), Some("zim"));
    assert_eq!(app.worker().unwrap().branch, "z");
}

#[test]
fn a_worker_is_ended_only_by_d_twice_on_the_workers_and_any_other_key_keeps_it() {
    let mut app = app();
    app.handle(Action::Prune);
    assert_eq!(app.pruning.as_deref(), Some("w1"));
    assert!(
        app.status.text.starts_with("D again ends one"),
        "{}",
        app.status.text
    );
    app.handle(Action::Down);
    assert_eq!(app.pruning, None);
    assert_eq!(app.status.text, "kept the worker");
    assert_eq!(app.workers().len(), 2);

    // Anywhere but the workers, D does nothing.
    app.handle(Action::Open);
    app.handle(Action::Prune);
    assert_eq!(app.pruning, None);
}

#[test]
fn an_attach_picks_a_worktree_then_a_session_and_is_made_with_no_editor() {
    let mut app = app();
    let board: PickupProject =
        serde_json::from_value(json!({ "project": "app", "repo": "app", "issues": [] })).unwrap();
    let mut work = NewWork::new("app".into(), board, vec!["opus".into()]);
    work.start_attach(
        serde_json::from_value(json!([{
            "path": "/code/wip", "branch": "wip", "head": "0123abcd",
            "sessions": [{ "id": "s1", "written_at": "2026-12-22T10:00:00Z" }],
        }]))
        .unwrap(),
    );
    app.new_work = Some(work);
    assert!(app.handle(Action::Open).is_none(), "its session next");
    assert!(matches!(
        app.new_work.as_ref().unwrap().wizard,
        Some(Wizard::Session { stray: 0, at: 0 })
    ));
    // No editor: the attach is asked of the daemon, here not there.
    assert!(app.handle(Action::Open).is_none());
    assert!(app.status.failed, "{}", app.status.text);
    assert!(app.new_work.as_ref().unwrap().wizard.is_none());
}
