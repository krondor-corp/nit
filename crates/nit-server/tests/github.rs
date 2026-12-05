//! Workers' PRs through the real router and job workers, against a
//! stand-in GitHub: a worker's PR is found, its review threads reach the
//! agent and its answers go back, failing checks and conflicts are said
//! in its task thread, and a draft worker stops hearing its PR once it is
//! marked ready.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use common::{git, github_pr, github_thread, GitHub, Server};
use nit_server::github::MARKER;
use nit_server::outbox::Outbox;
use nit_server::prs::{Watch, Watched};

/// A server watching `github`, with a repo `app` on GitHub and a worker on
/// `a` told `prompt`, in `mode`: the server, and the worker as listed.
async fn worker(github: &GitHub, mode: &str) -> (Server, Value) {
    let server = Server::with_github(&github.url).await;
    let path = server.git_repo("app");
    git(
        Path::new(&path),
        &["remote", "add", "origin", "git@github.com:k/app.git"],
    );
    server
        .ok("repo_add", json!({ "name": "app", "path": path }))
        .await;
    let spawn = json!({ "repo": "app", "branch": "a", "prompt": "add subtract", "pr_mode": mode });
    server.ok("worker_spawn", spawn).await;
    let worker = server.settled("app", "a").await;
    assert_eq!(worker["state"], "running", "{worker}");
    (server, worker)
}

async fn look(server: &Server) -> Watched {
    let watched = Watch::look(&server.state).await.unwrap();
    assert!(watched.failed.is_empty(), "{watched:?}");
    watched
}

async fn task(server: &Server) -> Value {
    let listed = server.ok("thread_ls", json!({})).await;
    let task = listed["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["task"] == true);
    task.cloned().expect("no task thread")
}

async fn from_github(server: &Server) -> Value {
    let listed = server.ok("thread_ls", json!({})).await;
    let found = listed["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["source"] == "github");
    found.cloned().expect("no thread from GitHub")
}

fn add_thread(github: &GitHub, id: &str, body: &str) {
    github.change(|pr| {
        let thread = github_thread(id, "src/lib.rs", 3, "rev", body);
        pr["reviewThreads"]["nodes"]
            .as_array_mut()
            .unwrap()
            .push(thread);
    });
}

fn comment(github: &GitHub, thread: &str, id: &str, body: &str) {
    github.change(|pr| {
        for t in pr["reviewThreads"]["nodes"].as_array_mut().unwrap() {
            if t["id"] == thread {
                t["comments"]["nodes"].as_array_mut().unwrap().push(json!({
                    "id": id, "body": body, "createdAt": "2026-12-01T11:00:00Z",
                    "author": { "login": "rev" },
                }));
            }
        }
    });
}

/// What the stand-in GitHub was asked to post, once the mirror job has
/// (and has had a moment to record where it posted).
async fn posted(github: &GitHub, count: usize) -> Vec<Value> {
    for _ in 0..200 {
        let posted = github.posted.lock().unwrap().clone();
        if posted.len() >= count {
            sleep(Duration::from_millis(200)).await;
            return posted;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("never posted {count}: {:?}", github.posted.lock().unwrap());
}

#[tokio::test]
async fn a_worker_is_told_how_to_open_its_pr_and_nit_finds_it_by_branch() {
    let github = GitHub::start(github_pr("other", 4)).await;
    let (server, _worker) = worker(&github, "ready").await;
    let told = &server.mux.sessions()[0].command;
    assert!(told.contains("gh pr create`)"), "{told}");

    // Not opened yet: nothing found, nothing changed.
    assert_eq!(look(&server).await, Watched::default());
    github.change(|pr| pr["headRefName"] = json!("a"));
    assert_eq!(look(&server).await.found, 1);
    let listed = server.settled("app", "a").await;
    assert_eq!(listed["pr"]["number"], 4, "{listed}");
    assert_eq!(listed["pr"]["state"], "open");
    assert_eq!(listed["pr_mode"], "ready");
}

#[tokio::test]
async fn a_review_thread_reaches_the_agent_and_its_answers_go_back_to_github() {
    let github = GitHub::start(github_pr("a", 5)).await;
    let (server, worker) = worker(&github, "ready").await;
    look(&server).await;

    add_thread(&github, "T1", "why not reuse add?");
    assert_eq!(look(&server).await.threads, 1);
    let thread = from_github(&server).await;
    assert_eq!(thread["path"], "src/lib.rs");
    assert_eq!(thread["state"], "pending");
    let first = &thread["messages"][0];
    assert_eq!(
        (&first["author"], &first["author_name"]),
        (&json!("github"), &json!("rev"))
    );
    assert!(first["body"]
        .as_str()
        .unwrap()
        .contains("why not reuse add?"));
    // Seen once, it is not read in again.
    assert_eq!(look(&server).await.threads, 0);

    let id = thread["id"].as_str().unwrap();
    let answer = json!({ "thread": id, "body": "it does now" });
    server
        .as_agent(worker["id"].as_str().unwrap(), "thread_say", answer)
        .await
        .unwrap();
    let posted_now = posted(&github, 1).await;
    let reply = posted_now[0]["reply"]["body"].as_str().unwrap();
    assert!(reply.starts_with("it does now"), "{reply}");
    // Signed with who answered: the stand-in agent names no model.
    let signed = format!("— *Claude Code, {MARKER}*");
    assert!(reply.ends_with(&signed), "{reply}");
    // Its own reply is not read back as the reviewer's.
    let again = look(&server).await;
    assert_eq!((again.threads, again.comments), (0, 0));

    comment(&github, "T1", "T1-c2", "thanks, and the tests?");
    assert_eq!(look(&server).await.comments, 1);
    let thread = server.ok("thread_get", json!({ "thread": id })).await;
    assert_eq!(thread["state"], "pending");
    assert_eq!(thread["messages"].as_array().unwrap().len(), 3);

    let close = json!({ "thread": id, "outcome": "resolved", "reason": "added them" });
    server
        .as_agent(worker["id"].as_str().unwrap(), "thread_close", close)
        .await
        .unwrap();
    let posted_now = posted(&github, 3).await;
    let reply = posted_now[1]["reply"]["body"].as_str().unwrap();
    assert!(reply.starts_with("added them"), "{reply}");
    assert_eq!(posted_now[2]["resolve"], "T1");
}

#[tokio::test]
async fn a_failing_check_and_a_conflict_are_said_once_in_the_task_thread() {
    let github = GitHub::start(github_pr("a", 6)).await;
    let (server, _worker) = worker(&github, "ready").await;
    assert_eq!(look(&server).await.reports, 0);

    github.change(|pr| {
        let check =
            &mut pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"]["nodes"][0];
        check["conclusion"] = json!("FAILURE");
    });
    assert_eq!(look(&server).await.reports, 1);
    let said = task(&server).await;
    let last = said["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["author"], "nit");
    let body = last["body"].as_str().unwrap();
    assert!(body.contains("CI failed on abcdef1: test"), "{body}");
    assert!(body.contains("error: test `adds` failed"), "{body}");
    assert_eq!(said["state"], "pending");
    assert_eq!(look(&server).await.reports, 0, "said twice");

    github.change(|pr| pr["mergeable"] = json!("CONFLICTING"));
    assert_eq!(look(&server).await.reports, 1);
    let last = task(&server).await["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert!(last["body"]
        .as_str()
        .unwrap()
        .contains("conflicts with its base"));
}

#[tokio::test]
async fn a_draft_worker_hears_its_pr_only_while_it_is_a_draft() {
    let mut pr = github_pr("a", 7);
    pr["isDraft"] = json!(true);
    let github = GitHub::start(pr).await;
    let (server, _worker) = worker(&github, "draft").await;
    let told = &server.mux.sessions()[0].command;
    assert!(told.contains("gh pr create --draft"), "{told}");

    add_thread(&github, "T1", "first pass looks off");
    assert_eq!(look(&server).await.threads, 1);

    // Marked ready for review: it is people's now.
    github.change(|pr| pr["isDraft"] = json!(false));
    add_thread(&github, "T2", "for the human reviewer");
    comment(&github, "T1", "T1-c2", "and this");
    let ready = look(&server).await;
    assert_eq!((ready.threads, ready.comments), (0, 0));
    let listed = server.settled("app", "a").await;
    assert_eq!(listed["pr"]["draft"], false, "{listed}");
}

#[tokio::test]
async fn a_merged_pr_ends_its_worker_its_worktree_and_its_branch_and_keeps_its_threads() {
    let github = GitHub::start(github_pr("a", 8)).await;
    let (server, worker) = worker(&github, "ready").await;
    add_thread(&github, "T1", "nit: rename");
    look(&server).await;
    let path = worker["path"].as_str().unwrap().to_string();
    // Left uncommitted: it has landed, so it goes too.
    fs::write(Path::new(&path).join("scratch.txt"), "notes\n").unwrap();

    github.change(|pr| pr["state"] = json!("MERGED"));
    assert_eq!(look(&server).await.merged, 1);
    let left = server.ok("worktree_ls", json!({})).await;
    assert_eq!(left["worktrees"], json!([]), "{left}");
    assert!(!Path::new(&path).exists());
    assert!(
        server.mux.sessions().iter().all(|s| !s.alive),
        "its session ended"
    );
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    let branches = Command::new("git")
        .args(["branch", "--list", "a"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&branches.stdout).trim(),
        "",
        "the branch stays"
    );
    // What was said is kept.
    let threads = server.ok("thread_ls", json!({})).await;
    assert_eq!(threads["threads"].as_array().unwrap().len(), 2, "{threads}");
}

#[tokio::test]
async fn answers_given_at_once_are_each_posted_once_in_order() {
    // What happened in the playground (2026-12-04): the agent answered and
    // resolved 50 ms apart, two senders ran at once, and each reply went
    // up twice.
    let github = GitHub::start(github_pr("a", 9)).await;
    let (server, worker) = worker(&github, "ready").await;
    add_thread(&github, "T1", "resolve this please");
    look(&server).await;
    let id = from_github(&server).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let agent = worker["id"].as_str().unwrap();

    let say = json!({ "thread": id, "body": "seen it" });
    let close = json!({ "thread": id, "outcome": "resolved", "reason": "nothing to change" });
    // One right after the other, as an agent makes them: each queues a
    // sender, and the two run at once.
    server.as_agent(agent, "thread_say", say).await.unwrap();
    server.as_agent(agent, "thread_close", close).await.unwrap();

    let posted_now = posted(&github, 3).await;
    // Given time to post anything twice, nothing more is.
    sleep(Duration::from_millis(500)).await;
    let all = github.posted.lock().unwrap().clone();
    assert_eq!(all.len(), 3, "{all:?}");
    assert!(posted_now[0]["reply"]["body"]
        .as_str()
        .unwrap()
        .starts_with("seen it"));
    assert!(posted_now[1]["reply"]["body"]
        .as_str()
        .unwrap()
        .starts_with("nothing to change"));
    assert_eq!(posted_now[2]["resolve"], "T1");
    let outbox = Outbox::ls(&server.state.db).await.unwrap();
    assert!(
        outbox.iter().all(|(_, _, state, _)| state == "sent"),
        "{outbox:?}"
    );

    // Its own posts, echoed back by GitHub, are not read in as comments.
    github.change(|pr| pr["reviewThreads"]["nodes"][0]["isResolved"] = json!(false));
    assert_eq!(look(&server).await.comments, 0);
}

#[tokio::test]
async fn a_review_thread_on_lines_is_on_those_lines_of_the_pr_s_head_quoted() {
    let github = GitHub::start(github_pr("a", 10)).await;
    let (server, worker) = worker(&github, "ready").await;
    let dir = Path::new(worker["path"].as_str().unwrap()).to_path_buf();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), "one\ntwo\nthree\nfour\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "lib"]);
    let head = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let head = String::from_utf8(head.stdout).unwrap().trim().to_string();
    github.change(|pr| {
        pr["headRefOid"] = json!(head);
        let mut thread = github_thread("T1", "src/lib.rs", 3, "rev", "why two and three?");
        thread["startLine"] = json!(2);
        pr["reviewThreads"]["nodes"] = json!([thread]);
    });
    look(&server).await;

    let thread = from_github(&server).await;
    assert_eq!(thread["lines"], json!({ "start": 2, "end": 3 }), "{thread}");
    assert_eq!(thread["snapshot"], head.as_str());
    assert_eq!(thread["quote"], "two\nthree");
    assert_eq!(thread["messages"][0]["body"], "why two and three?");

    // Lines of a head the repo doesn't have: the file, with its line said.
    github.change(|pr| {
        pr["headRefOid"] = json!("abcdef1234567890");
        let thread = github_thread("T2", "src/lib.rs", 4, "rev", "and four?");
        pr["reviewThreads"]["nodes"]
            .as_array_mut()
            .unwrap()
            .push(thread);
    });
    look(&server).await;
    let listed = server.ok("thread_ls", json!({})).await;
    let other = listed["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["messages"][0]["body"] == "(line 4) and four?")
        .cloned();
    assert!(other.is_some_and(|t| t["lines"].is_null()), "{listed}");
}

#[tokio::test]
async fn a_worker_s_pr_is_looked_at_when_asked_not_only_each_minute() {
    let github = GitHub::start(github_pr("a", 11)).await;
    let (server, _worker) = worker(&github, "ready").await;
    add_thread(&github, "T1", "asked for now");
    let looked = server
        .ok("worker_look", json!({ "repo": "app", "branch": "a" }))
        .await;
    assert_eq!(looked["found"], true, "{looked}");
    assert_eq!(looked["threads"], 1);
    assert_eq!(from_github(&server).await["state"], "pending");
}
