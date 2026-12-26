//! Workers following their Linear issues, through the real router and job
//! workers, against a stand-in Linear and GitHub: closing an issue ends
//! its worker, but never mid-answer, over uncommitted work or in place of
//! a merge; a worker in a home closes its issue by its task thread; and
//! what people change and say on an issue reaches its worker's agent.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::header::AUTHORIZATION;
use axum::http::HeaderMap;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::time::sleep;

use common::{git, github_pr, linear, linear_issue, GitHub, Server, LINEAR_KEY};
use nit_server::issues::{Watch, Watched};
use nit_server::pickup::Survey;
use nit_server::prs;

/// How the stand-in Linear is, when it is asked where issues are.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Linear {
    Up,
    Down,
    /// It answers, with no issues.
    Bare,
}

/// A stand-in Linear holding KRO-1 to KRO-3 that a test can take down, and
/// that counts how often it was asked how issues are.
struct Switched {
    url: String,
    how: Arc<Mutex<Linear>>,
    asked: Arc<Mutex<usize>>,
}

impl Switched {
    async fn start() -> Self {
        let issues = ["KRO-1", "KRO-2", "KRO-3"].map(|id| {
            let mut issue = linear_issue(id, &format!("Do {id}"), "");
            issue["inverseRelations"] = json!({ "nodes": [] });
            issue
        });
        let behind = linear(json!(issues), json!([])).await;
        let how = Arc::new(Mutex::new(Linear::Up));
        let asked = Arc::new(Mutex::new(0));
        let (is, count) = (how.clone(), asked.clone());
        let answer = move |headers: HeaderMap, Json(body): Json<Value>| {
            let (behind, how) = (behind.clone(), *is.lock().unwrap());
            let states = body["query"].as_str().unwrap().contains("IssueNews");
            if states {
                *count.lock().unwrap() += 1;
            }
            async move {
                match how {
                    Linear::Down => return Json(json!({ "errors": [{ "message": "down" }] })),
                    Linear::Bare if states => {
                        return Json(
                            json!({ "data": { "issues": { "nodes": [] }, "comments": { "nodes": [] } } }),
                        )
                    }
                    _ => {}
                }
                let key = headers[AUTHORIZATION].to_str().unwrap();
                let passed = reqwest::Client::new()
                    .post(behind)
                    .header(AUTHORIZATION, key)
                    .json(&body)
                    .send()
                    .await
                    .unwrap();
                Json(passed.json().await.unwrap())
            }
        };
        let app = Router::new().route("/graphql", post(answer));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            url: format!("http://{address}/graphql"),
            how,
            asked,
        }
    }

    fn is(&self, how: Linear) {
        *self.how.lock().unwrap() = how;
    }
}

/// A server on `linear` with a repo `app` and the profile `ada`, who has
/// a home; and the home.
async fn on(linear: &Switched) -> (Server, PathBuf) {
    set_up(
        Server::with_linear_key(&linear.url, Some(LINEAR_KEY)).await,
        "",
    )
    .await
}

async fn set_up(server: Server, more: &str) -> (Server, PathBuf) {
    let root = server.dir.path().canonicalize().unwrap();
    let home = root.join("ada-home");
    server.agents(&format!(
        "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{bin}\"\n\
         config_dir = \"{settings}\"\n\
         [profiles.ada]\nkey_file = \"{root}/linear-key\"\nteam = \"KRO\"\nhome = \"{home}\"\n{more}",
        bin = server.harness("agent", "9.9.9"),
        settings = server.claude_dir(),
        root = root.display(),
        home = home.display(),
    ));
    let config = server.state.config().await.unwrap();
    let db = &server.state.db;
    server.state.declared.reconcile(&config, db).await;
    let path = server.git_repo("app");
    server.register("app", &path).await;
    (server, home)
}

/// Start a worker on `issue` in `repo`, called `a`: it, running.
async fn spawn(server: &Server, repo: &str, issue: &str) -> Value {
    let spawn = json!({ "repo": repo, "branch": "a", "issue": issue });
    server.ok("worker_spawn", spawn).await;
    let worker = server.settled(repo, "a").await;
    assert_eq!(worker["state"], "running", "{worker}");
    // Linear is told, before a test says otherwise.
    for _ in 0..200 {
        if state_of(server, issue).await != "unstarted" {
            return worker;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("{issue} was never started");
}

async fn state_of(server: &Server, issue: &str) -> String {
    let issue = server.ok("issue_get", json!({ "issue": issue })).await;
    issue["state"].as_str().unwrap().to_string()
}

/// A person moves `issue` in Linear.
async fn move_to(server: &Server, issue: &str, state: &str) {
    let set = json!({ "issue": issue, "state": state });
    server.ok("issue_set", set).await;
}

async fn look(server: &Server) -> Watched {
    let watched = Watch::look(&server.state).await.unwrap();
    assert!(watched.failed.is_empty(), "{watched:?}");
    watched
}

/// What a pass that only ended one worker did.
fn ended() -> Watched {
    Watched {
        ended: 1,
        ..Watched::default()
    }
}

fn waiting() -> Watched {
    Watched {
        waiting: 1,
        ..Watched::default()
    }
}

fn left() -> Watched {
    Watched {
        left: 1,
        ..Watched::default()
    }
}

/// The agent of `worker` says it is `activity`, as its hooks do.
async fn is(server: &Server, worker: &Value, activity: &str) {
    let report = json!({ "worker": worker["id"], "activity": activity });
    server.ok("worker_report", report).await;
}

/// The one thread there is: the worker's task.
async fn task(server: &Server) -> Value {
    let listed = server.ok("thread_ls", json!({})).await;
    let threads = listed["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 1, "{listed}");
    assert_eq!(threads[0]["task"], true, "{listed}");
    threads[0].clone()
}

/// The agent of `worker` answers its task by `tool`, with `args` beside
/// the thread.
async fn answers(server: &Server, worker: &Value, tool: &str, mut args: Value) {
    args["thread"] = task(server).await["id"].clone();
    let id = worker["id"].as_str().unwrap();
    server.as_agent(id, tool, args).await.unwrap();
}

/// The agent of `worker` finishes: it says so, and stops.
async fn finishes(server: &Server, worker: &Value) {
    answers(server, worker, "thread_say", json!({ "body": "all done" })).await;
    is(server, worker, "idle").await;
}

async fn workers(server: &Server) -> usize {
    let listed = server.ok("worktree_ls", json!({})).await;
    let listed = listed["worktrees"].as_array().unwrap().clone();
    // The profile's standing worker is always there.
    listed.iter().filter(|w| w["branch"] != "home").count()
}

fn alive(server: &Server) -> usize {
    server.mux.sessions().iter().filter(|s| s.alive).count()
}

fn dir(worker: &Value) -> &Path {
    Path::new(worker["path"].as_str().unwrap())
}

/// Whether the repo `app` has the local branch `a`.
fn has_branch(server: &Server) -> bool {
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    let listed = Command::new("git")
        .args(["branch", "--list", "a"])
        .current_dir(repo)
        .output()
        .unwrap();
    !listed.stdout.is_empty()
}

#[tokio::test]
async fn an_issue_completed_mid_turn_ends_its_worker_once_the_agent_has_answered_and_stopped() {
    let linear = Switched::start().await;
    let (server, home) = on(&linear).await;
    for repo in ["app", "ada"] {
        let issue = if repo == "app" { "KRO-1" } else { "KRO-2" };
        let worker = spawn(&server, repo, issue).await;
        is(&server, &worker, "working").await;
        assert_eq!(look(&server).await, Watched::default());

        move_to(&server, issue, "completed").await;
        assert_eq!(look(&server).await, waiting(), "{repo}: mid-turn");
        // Stopping with its task unanswered, it is kept going.
        is(&server, &worker, "idle").await;
        assert_eq!(look(&server).await, waiting(), "{repo}: it owes an answer");
        // Asked something as it finishes, it answers that first.
        let id = worker["id"].as_str().unwrap();
        let of_it = json!({ "repo": repo, "branch": "a" });
        let threads = server.ok("thread_ls", of_it).await;
        let say = json!({ "thread": threads["threads"][0]["id"], "body": "all done" });
        server.as_agent(id, "thread_say", say).await.unwrap();
        assert_eq!(look(&server).await, waiting(), "{repo}: still in its turn");
        is(&server, &worker, "idle").await;
        assert_eq!(look(&server).await, ended(), "{repo}");
        assert_eq!((workers(&server).await, alive(&server)), (0, 0), "{repo}");
        // A worktree goes and its branch is kept; a home stays.
        assert_eq!(dir(&worker).exists(), repo == "ada", "{repo}");
        assert!(has_branch(&server));
    }
    assert!(home.exists());
    // What was said is kept.
    let threads = server.ok("thread_ls", json!({})).await;
    assert_eq!(threads["threads"].as_array().unwrap().len(), 2, "{threads}");
}

#[tokio::test]
async fn an_issue_canceled_mid_turn_ends_its_worker_now() {
    let linear = Switched::start().await;
    let (server, home) = on(&linear).await;
    for (repo, issue) in [("app", "KRO-1"), ("ada", "KRO-2")] {
        let worker = spawn(&server, repo, issue).await;
        is(&server, &worker, "working").await;
        fs::write(home.join("notes.txt"), "kept\n").unwrap();
        move_to(&server, issue, "canceled").await;
        assert_eq!(look(&server).await, ended(), "{repo}");
        assert_eq!((workers(&server).await, alive(&server)), (0, 0), "{repo}");
    }
    assert!(home.join("notes.txt").exists(), "a home is never removed");
}

#[tokio::test]
async fn a_worker_whose_session_has_ended_is_ended_with_its_issue_though_its_task_is_unanswered() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    let worker = spawn(&server, "app", "KRO-1").await;
    is(&server, &worker, "working").await;
    server.mux.end(&server.mux.sessions()[0].id);
    move_to(&server, "KRO-1", "completed").await;
    assert_eq!(look(&server).await, ended());
}

#[tokio::test]
async fn uncommitted_work_is_kept_and_said_once_with_the_session_left_up() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    for (issue, state) in [("KRO-1", "completed"), ("KRO-2", "canceled")] {
        let worker = spawn(&server, "app", issue).await;
        let threads = json!({ "repo": "app", "branch": "a" });
        let said = |listed: Value| listed["threads"][0].clone();
        let mine = said(server.ok("thread_ls", threads.clone()).await);
        let say = json!({ "thread": mine["id"], "body": "nearly" });
        let id = worker["id"].as_str().unwrap();
        server.as_agent(id, "thread_say", say).await.unwrap();
        is(&server, &worker, "idle").await;
        let scratch = dir(&worker).join("scratch.txt");
        fs::write(&scratch, "notes\n").unwrap();

        move_to(&server, issue, state).await;
        assert_eq!(look(&server).await, left(), "{state}");
        assert!(scratch.exists());
        assert_eq!((workers(&server).await, alive(&server)), (1, 1), "{state}");
        let task = said(server.ok("thread_ls", threads.clone()).await);
        // For its person, not the agent: nothing is to be done.
        assert_eq!(task["state"], "answered", "{task}");
        assert_eq!(task["unread"], true, "{task}");
        let messages = task["messages"].as_array().unwrap();
        let last = messages.last().unwrap();
        assert_eq!(last["author"], "nit");
        let body = last["body"].as_str().unwrap();
        assert!(body.contains(&format!("{issue} is {state}")), "{body}");
        assert!(body.contains("uncommitted work"), "{body}");

        assert_eq!(look(&server).await, Watched::default(), "said twice");
        let rm = json!({ "repo": "app", "branch": "a", "force": true });
        server.ok("worktree_rm", rm).await;
    }
}

/// A server on `linear` and `github`, with a worker on KRO-1 in a repo
/// that is on GitHub, its agent done.
async fn with_pr(linear: &Switched, github: &GitHub) -> (Server, Value) {
    let server = Server::with_linear_and_github(&linear.url, &github.url).await;
    let (server, _home) = set_up(server, "").await;
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    let origin = "git@github.com:k/app.git";
    git(&repo, &["remote", "add", "origin", origin]);
    let worker = spawn(&server, "app", "KRO-1").await;
    finishes(&server, &worker).await;
    (server, worker)
}

#[tokio::test]
async fn a_worker_with_an_open_pr_is_left_to_the_merge() {
    let linear = Switched::start().await;
    let github = GitHub::start(github_pr("a", 4)).await;
    let (server, _worker) = with_pr(&linear, &github).await;

    // Opened since nit last looked, and found before anything is ended.
    move_to(&server, "KRO-1", "completed").await;
    assert_eq!(look(&server).await, Watched::default());
    assert_eq!(server.settled("app", "a").await["pr"]["number"], 4);
    assert_eq!(task(&server).await["messages"].as_array().unwrap().len(), 2);

    // Canceled, it is left too, and that is said, once.
    move_to(&server, "KRO-1", "started").await;
    look(&server).await;
    move_to(&server, "KRO-1", "canceled").await;
    assert_eq!(look(&server).await, left());
    assert_eq!(look(&server).await, Watched::default());
    let task = task(&server).await;
    let last = task["messages"].as_array().unwrap().last().unwrap();
    let body = last["body"].as_str().unwrap();
    assert!(body.contains("its PR #4 is open"), "{body}");
    assert_eq!(alive(&server), 1);
}

#[tokio::test]
async fn a_completed_issue_whose_pr_is_then_closed_unmerged_ends_its_worker() {
    let linear = Switched::start().await;
    let github = GitHub::start(github_pr("a", 5)).await;
    let (server, _worker) = with_pr(&linear, &github).await;
    move_to(&server, "KRO-1", "completed").await;
    assert_eq!(look(&server).await, Watched::default());
    github.change(|pr| pr["state"] = json!("CLOSED"));
    prs::Watch::look(&server.state).await.unwrap();
    assert_eq!(look(&server).await, ended());
    assert!(has_branch(&server), "what it committed is kept");
}

#[tokio::test]
async fn an_issue_closed_and_its_pr_merged_in_the_same_minute_end_as_a_merge() {
    // Whether or not nit had seen the PR before it merged.
    for seen in [true, false] {
        let linear = Switched::start().await;
        let github = GitHub::start(github_pr("a", 6)).await;
        let (server, _worker) = with_pr(&linear, &github).await;
        if seen {
            prs::Watch::look(&server.state).await.unwrap();
        }
        github.change(|pr| pr["state"] = json!("MERGED"));
        move_to(&server, "KRO-1", "completed").await;
        // The issue is looked at first, and the PR after it.
        assert_eq!(look(&server).await.ended, 0, "seen: {seen}");
        prs::Watch::look(&server.state).await.unwrap();
        assert_eq!((workers(&server).await, alive(&server)), (0, 0));
        assert!(!has_branch(&server), "seen: {seen}: the branch stays");
    }
}

#[tokio::test]
async fn a_worker_whose_pr_cannot_be_looked_at_is_left_until_it_can() {
    let linear = Switched::start().await;
    let github = GitHub::start(github_pr("other", 7)).await;
    let nowhere = GitHub {
        url: "http://127.0.0.1:9".to_string(),
        ..github
    };
    let (server, _worker) = with_pr(&linear, &nowhere).await;
    move_to(&server, "KRO-1", "completed").await;
    let watched = Watch::look(&server.state).await.unwrap();
    assert_eq!(watched.ended, 0, "{watched:?}");
    assert!(watched.failed[0].contains("PR can't be looked at"));
    assert_eq!(workers(&server).await, 1);
}

#[tokio::test]
async fn linear_down_or_an_issue_it_does_not_return_changes_nothing() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    let worker = spawn(&server, "app", "KRO-1").await;
    finishes(&server, &worker).await;
    move_to(&server, "KRO-1", "completed").await;

    linear.is(Linear::Down);
    let watched = Watch::look(&server.state).await.unwrap();
    assert_eq!(watched.ended, 0, "{watched:?}");
    assert!(watched.failed[0].starts_with("`ada`: "), "{watched:?}");
    linear.is(Linear::Bare);
    assert_eq!(look(&server).await, Watched::default());
    assert_eq!((workers(&server).await, alive(&server)), (1, 1));

    // The closing is not lost for having been missed.
    linear.is(Linear::Up);
    assert_eq!(look(&server).await, ended());
}

#[tokio::test]
async fn a_worker_started_on_a_closed_issue_is_ended_only_once_it_is_closed_again() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    for (repo, issue, state) in [("app", "KRO-1", "completed"), ("ada", "KRO-2", "canceled")] {
        move_to(&server, issue, state).await;
        let worker = spawn(&server, repo, issue).await;
        assert_eq!(state_of(&server, issue).await, state, "it is not reopened");
        is(&server, &worker, "working").await;
        assert_eq!(look(&server).await, Watched::default(), "{state}");

        move_to(&server, issue, "started").await;
        assert_eq!(look(&server).await, Watched::default(), "{state}");
        move_to(&server, issue, "canceled").await;
        assert_eq!(look(&server).await, ended(), "{state}");
    }
}

#[tokio::test]
async fn an_issue_put_back_to_todo_is_picked_up_by_a_new_worker() {
    let linear = Switched::start().await;
    let server = Server::with_linear_key(&linear.url, Some(LINEAR_KEY)).await;
    let rule = "[[profiles.ada.rules]]\nname = \"bot\"\nagent = \"agent\"\nlabels = [\"bot\"]\n\
         [profiles.ada.spawn]\napp = { linear_project = \"app\" }\n";
    let (server, _home) = set_up(server, rule).await;
    for id in ["KRO-2", "KRO-3"] {
        move_to(&server, id, "backlog").await;
    }
    let first = Survey::pick_up(&server.state).await.unwrap();
    assert_eq!(first.started.len(), 1, "{first:?}");
    let branch = first.started[0].branch.clone();
    let old = server.settled("app", &branch).await;
    move_to(&server, "KRO-1", "canceled").await;
    assert_eq!(look(&server).await, ended());

    move_to(&server, "KRO-1", "unstarted").await;
    assert_eq!(look(&server).await, Watched::default());
    let again = Survey::pick_up(&server.state).await.unwrap();
    assert_eq!(again.started.len(), 1, "{again:?}");
    let new = server.settled("app", &branch).await;
    assert_eq!(new["state"], "running", "{new}");
    assert_ne!(new["id"], old["id"]);
    assert_eq!(look(&server).await.ended, 0);
}

#[tokio::test]
async fn a_worker_in_a_home_completes_its_issue_by_resolving_its_task_and_is_then_ended() {
    let linear = Switched::start().await;
    let (server, home) = on(&linear).await;
    let worker = spawn(&server, "ada", "KRO-1").await;
    is(&server, &worker, "working").await;
    // Said and left open, the work is to be looked at.
    let look_at_it = json!({ "body": "have a look" });
    answers(&server, &worker, "thread_say", look_at_it).await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(state_of(&server, "KRO-1").await, "started");

    // Resolved while Linear is down, the move waits for it: however long
    // that is, not the few tries in a row a job gets.
    linear.is(Linear::Down);
    let done = json!({ "outcome": "resolved", "reason": "sent it" });
    answers(&server, &worker, "thread_close", done).await;
    let db = &server.state.db;
    let queued = "job_type = 'complete-issue' AND status = 'Pending' \
                  AND run_at > strftime('%s', 'now') + 30";
    let mut later = 0;
    for _ in 0..400 {
        let count = format!("SELECT COUNT(*) FROM Jobs WHERE {queued}");
        later = sqlx::query_scalar(&count).fetch_one(&**db).await.unwrap();
        if later == 1 {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(later, 1, "it is to be tried again in a while");
    linear.is(Linear::Up);
    // That while passes.
    let due = format!("UPDATE Jobs SET run_at = 0 WHERE {queued}");
    sqlx::query(&due).execute(&**db).await.unwrap();
    for _ in 0..400 {
        if state_of(&server, "KRO-1").await == "completed" {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(state_of(&server, "KRO-1").await, "completed");
    assert_eq!(look(&server).await, waiting(), "it is still in its turn");
    is(&server, &worker, "idle").await;
    assert_eq!(look(&server).await, ended());
    assert!(home.exists());
}

#[tokio::test]
async fn only_a_home_worker_s_resolved_task_moves_an_open_issue() {
    let linear = Switched::start().await;
    for (repo, issue, outcome, from) in [
        ("ada", "KRO-1", "ignored", "started"),
        ("app", "KRO-2", "resolved", "started"),
        ("ada", "KRO-3", "resolved", "canceled"),
    ] {
        let (server, _home) = on(&linear).await;
        let worker = spawn(&server, repo, issue).await;
        move_to(&server, issue, from).await;
        let close = json!({ "outcome": outcome, "reason": "that is that" });
        answers(&server, &worker, "thread_close", close).await;
        sleep(Duration::from_millis(500)).await;
        assert_eq!(state_of(&server, issue).await, from, "{repo} {outcome}");
    }
}

#[tokio::test]
async fn a_profile_is_asked_once_about_all_its_workers_issues() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    assert_eq!(look(&server).await, Watched::default());
    assert_eq!(*linear.asked.lock().unwrap(), 0, "there is none to ask of");
    spawn(&server, "app", "KRO-1").await;
    for (repo, issue) in [("app", "KRO-2"), ("ada", "KRO-3")] {
        let another = json!({ "repo": repo, "branch": "b", "issue": issue });
        server.ok("worker_spawn", another).await;
        server.settled(repo, "b").await;
    }
    // Each spawn asked too, for what had been said on its issue.
    *linear.asked.lock().unwrap() = 0;
    look(&server).await;
    assert_eq!(*linear.asked.lock().unwrap(), 1);
}

/// Ask the stand-in at `linear` for `query`, as a person's Linear app
/// does: nothing nit made.
async fn in_linear(linear: &Switched, query: &str, variables: Value) {
    let answer: Value = reqwest::Client::new()
        .post(&linear.url)
        .header(AUTHORIZATION, LINEAR_KEY)
        .json(&json!({ "query": query, "variables": variables }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(answer["errors"].is_null(), "{answer}");
}

/// A comment `id` by `by` on `issue`, the `minute`th of an hour.
fn comment_by(by: &str, issue: &str, id: &str, minute: u32) -> Value {
    json!({
        "id": id,
        "body": format!("{id}, says {by}"),
        "quotedText": null,
        "createdAt": format!("2026-12-24T09:{minute:02}:00.000Z"),
        "user": { "name": by, "app": false },
        "botActor": null,
        "issue": { "identifier": issue },
        "documentContent": null,
    })
}

async fn comments(linear: &Switched, issue: &str, comment: Value) {
    let variables = json!({ "on": issue, "comment": comment });
    in_linear(linear, "mutation AddComment", variables).await;
}

/// A person changes `issue` in Linear.
async fn edits(linear: &Switched, issue: &str, input: Value) {
    let variables = json!({ "issueId": format!("uuid-{issue}"), "input": input });
    in_linear(linear, "mutation UpdateIssue", variables).await;
}

fn heard(comments: usize, edits: usize) -> Watched {
    Watched {
        comments,
        edits,
        ..Watched::default()
    }
}

/// What was last said in the worker's task.
async fn last_said(server: &Server) -> Value {
    let task = task(server).await;
    task["messages"].as_array().unwrap().last().unwrap().clone()
}

/// The worker's task, once it has been given to its agent.
async fn delivered(server: &Server) -> Value {
    for _ in 0..200 {
        let task = task(server).await;
        if task["state"] == "delivered" {
            return task;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("never delivered: {}", task(server).await);
}

#[tokio::test]
async fn a_comment_on_the_issue_is_said_once_in_the_task_by_who_wrote_it_and_reopens_it() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    let worker = spawn(&server, "app", "KRO-1").await;
    let done = json!({ "outcome": "resolved", "reason": "did it" });
    answers(&server, &worker, "thread_close", done).await;
    is(&server, &worker, "idle").await;
    assert_eq!(look(&server).await, Watched::default());

    // The key's own user is named as anyone is.
    comments(&linear, "KRO-1", comment_by("Ada", "KRO-1", "c1", 1)).await;
    comments(&linear, "KRO-1", comment_by("Bob", "KRO-1", "c2", 2)).await;
    // On another issue, it is not this worker's.
    comments(&linear, "KRO-2", comment_by("Bob", "KRO-2", "c3", 3)).await;
    assert_eq!(look(&server).await, heard(2, 0));
    let given = delivered(&server).await;
    let messages = given["messages"].as_array().unwrap();
    let said: Vec<(&Value, &Value, &Value)> = messages[2..]
        .iter()
        .map(|m| (&m["author"], &m["author_name"], &m["body"]))
        .collect();
    assert_eq!(
        json!(said),
        json!([
            ["linear", "Ada", "c1, says Ada"],
            ["linear", "Bob", "c2, says Bob"],
        ])
    );
    assert_eq!(look(&server).await, Watched::default(), "said twice");

    // A later one is said, and what it is on is quoted.
    let mut inline = comment_by("Bob", "KRO-1", "c4", 4);
    inline["issue"] = Value::Null;
    inline["documentContent"] = json!({ "issue": { "identifier": "KRO-1" } });
    inline["quotedText"] = json!("the first line");
    comments(&linear, "KRO-1", inline).await;
    assert_eq!(look(&server).await, heard(1, 0));
    let body = last_said(&server).await["body"].clone();
    assert_eq!(body, "> the first line\n\nc4, says Bob");
}

#[tokio::test]
async fn a_comment_on_an_issue_whose_worker_s_session_has_ended_resumes_it() {
    let linear = Switched::start().await;
    for repo in ["app", "ada"] {
        let (server, _home) = on(&linear).await;
        let worker = spawn(&server, repo, "KRO-1").await;
        finishes(&server, &worker).await;
        server.mux.end(&server.mux.sessions()[0].id);
        assert_eq!(server.settled(repo, "a").await["state"], "exited");

        let id = format!("again-{repo}");
        let minute = if repo == "app" { 1 } else { 2 };
        comments(&linear, "KRO-1", comment_by("Bob", "KRO-1", &id, minute)).await;
        assert_eq!(look(&server).await, heard(1, 0), "{repo}");
        delivered(&server).await;
        let resumed = server.settled(repo, "a").await;
        assert_eq!(resumed["state"], "running", "{resumed}");
        assert_eq!(resumed["id"], worker["id"]);
        assert_eq!(alive(&server), 1, "{repo}");
    }
}

#[tokio::test]
async fn a_new_title_or_description_is_said_once_with_its_text() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    let worker = spawn(&server, "app", "KRO-1").await;
    finishes(&server, &worker).await;
    let said = |message: Value| message["body"].as_str().unwrap().to_string();

    edits(&linear, "KRO-1", json!({ "title": "Do it well" })).await;
    assert_eq!(look(&server).await, heard(0, 1));
    let message = last_said(&server).await;
    assert_eq!(message["author"], "nit");
    let body = said(message);
    assert!(body.contains("KRO-1 was changed in Linear"), "{body}");
    assert!(body.contains("Its title is now: Do it well"), "{body}");
    assert!(!body.contains("description is"), "{body}");
    assert_eq!(look(&server).await, Watched::default(), "said twice");
    delivered(&server).await;

    edits(&linear, "KRO-1", json!({ "description": "In two steps." })).await;
    assert_eq!(look(&server).await, heard(0, 1));
    let body = said(last_said(&server).await);
    assert!(body.contains("now:\n\nIn two steps."), "{body}");
    assert!(!body.contains("title"), "{body}");

    // Put back as it was, that is a change too.
    edits(&linear, "KRO-1", json!({ "description": "" })).await;
    assert_eq!(look(&server).await, heard(0, 1));
    let body = said(last_said(&server).await);
    assert!(body.contains("description is now empty"), "{body}");
}

#[tokio::test]
async fn bots_comments_other_changes_and_the_agent_s_own_are_not_said() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    let worker = spawn(&server, "app", "KRO-1").await;
    finishes(&server, &worker).await;

    let mut integration = comment_by("x", "KRO-1", "link", 1);
    integration["user"] = Value::Null;
    integration["botActor"] = json!({ "type": "integration" });
    let mut credited = comment_by("Ada", "KRO-1", "workflow", 2);
    credited["botActor"] = json!({ "type": "workflow" });
    let mut app = comment_by("An App", "KRO-1", "app", 3);
    app["user"]["app"] = json!(true);
    for comment in [integration, credited, app] {
        comments(&linear, "KRO-1", comment).await;
    }
    let other = json!({ "priority": 1, "addedLabelIds": ["label-docs"], "assigneeId": "u-bob" });
    edits(&linear, "KRO-1", other).await;
    assert_eq!(look(&server).await, Watched::default());

    // What the agent itself makes of its issue it knows. What someone
    // else changed meanwhile it does not.
    edits(&linear, "KRO-1", json!({ "title": "Renamed" })).await;
    let set = json!({ "issue": "KRO-1", "description": "The plan: …" });
    let id = worker["id"].as_str().unwrap();
    server.as_agent(id, "issue_set", set).await.unwrap();
    assert_eq!(look(&server).await, heard(0, 1));
    let body = last_said(&server).await["body"].to_string();
    assert!(body.contains("Renamed"), "{body}");
    assert!(!body.contains("The plan"), "{body}");
}

#[tokio::test]
async fn comments_from_before_the_worker_started_are_in_its_brief_and_not_said_again() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    comments(&linear, "KRO-1", comment_by("Bob", "KRO-1", "early", 1)).await;
    let mut link = comment_by("x", "KRO-1", "a-link", 2);
    link["user"] = Value::Null;
    comments(&linear, "KRO-1", link).await;

    let worker = spawn(&server, "app", "KRO-1").await;
    let brief = last_said(&server).await["body"].to_string();
    assert!(brief.contains("Comment by Bob"), "{brief}");
    assert!(brief.contains("early, says Bob"), "{brief}");
    assert!(!brief.contains("a-link"), "{brief}");
    finishes(&server, &worker).await;
    assert_eq!(look(&server).await, Watched::default());

    // Nor to a worker from before nit kept what its agent was told, which
    // hears what comes next.
    let forget = "UPDATE worktrees SET issue_title = NULL, issue_description = NULL, \
                  issue_comments_to = NULL";
    let db = &server.state.db;
    sqlx::query(forget).execute(&**db).await.unwrap();
    assert_eq!(look(&server).await, Watched::default());
    comments(&linear, "KRO-1", comment_by("Bob", "KRO-1", "late", 3)).await;
    assert_eq!(look(&server).await, heard(1, 0));
}

#[tokio::test]
async fn what_is_said_while_linear_is_down_is_heard_once_it_is_back() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    let worker = spawn(&server, "app", "KRO-1").await;
    finishes(&server, &worker).await;
    comments(&linear, "KRO-1", comment_by("Bob", "KRO-1", "c1", 1)).await;
    linear.is(Linear::Down);
    let watched = Watch::look(&server.state).await.unwrap();
    assert_eq!(watched.comments, 0, "{watched:?}");
    linear.is(Linear::Up);
    assert_eq!(look(&server).await, heard(1, 0));
}

#[tokio::test]
async fn a_comment_on_an_issue_being_canceled_does_not_keep_its_worker() {
    let linear = Switched::start().await;
    let (server, _home) = on(&linear).await;
    spawn(&server, "app", "KRO-1").await;
    comments(
        &linear,
        "KRO-1",
        comment_by("Bob", "KRO-1", "never-mind", 1),
    )
    .await;
    move_to(&server, "KRO-1", "canceled").await;
    assert_eq!(look(&server).await, ended());
}
