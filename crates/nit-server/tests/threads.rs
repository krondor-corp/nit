//! Threads through the real router: started by you, delivered to a
//! worker's agent as it stops, typed into it when it is idle, or as a new
//! conversation when its session is gone; answered only through nit's
//! tools; and never let go unanswered.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use common::Server;
use nit_api::threads::ThreadState;
use nit_server::threads::reduce;

/// A server with a repo `app` and a running worker on `a`: the server,
/// and the worker as listed.
async fn worker() -> (Server, Value) {
    let server = Server::new().await;
    let path = server.git_repo("app");
    server.register("app", &path).await;
    server
        .ok("worker_spawn", json!({ "repo": "app", "branch": "a" }))
        .await;
    let worker = server.settled("app", "a").await;
    assert_eq!(worker["state"], "running", "{worker}");
    (server, worker)
}

fn id(value: &Value) -> &str {
    value["id"].as_str().unwrap()
}

/// The agent took a prompt: what is sent to it now waits for its stop.
async fn work(server: &Server, worker: &Value) {
    server
        .ok(
            "worker_report",
            json!({ "worker": id(worker), "activity": "working" }),
        )
        .await;
}

/// What the worker's hook is told when its agent stops.
async fn stop(server: &Server, worker: &Value) -> Value {
    server
        .ok(
            "worker_report",
            json!({ "worker": id(worker), "activity": "idle" }),
        )
        .await
}

fn hold(stopped: &Value) -> &str {
    stopped["hold"].as_str().unwrap_or("")
}

async fn thread(server: &Server, thread: &str) -> Value {
    server.ok("thread_get", json!({ "thread": thread })).await
}

fn commit_in(dir: &Path, message: &str) -> String {
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", message]);
    git(&["rev-parse", "HEAD"])
}

#[tokio::test]
async fn each_message_keeps_the_worktree_as_it_was_so_what_changed_between_two_can_be_shown() {
    let (server, worker) = worker().await;
    let dir = Path::new(worker["path"].as_str().unwrap()).to_path_buf();
    fs::write(dir.join("src.rs"), "fn sub() {}\n").unwrap();
    let snap = server
        .ok("worktree_diff", json!({ "repo": "app", "branch": "a" }))
        .await;
    let made = server
        .ok(
            "thread_comment",
            json!({
                "repo": "app", "branch": "a", "body": "reuse add?",
                "path": "src.rs", "lines": { "start": 1, "end": 1 },
                "snapshot": snap["to"],
            }),
        )
        .await;
    let thread = id(&made).to_string();
    // The first message is the code you were looking at.
    assert_eq!(made["messages"][0]["snapshot"], snap["to"]);

    // The agent changes the code, then answers.
    fs::write(dir.join("src.rs"), "fn sub() { add() }\n").unwrap();
    let answered = server
        .as_agent(
            id(&worker),
            "thread_say",
            json!({ "thread": thread, "body": "it does now" }),
        )
        .await
        .unwrap();
    let (asked, said) = (
        answered["messages"][0]["snapshot"].as_str().unwrap(),
        answered["messages"][1]["snapshot"].as_str().unwrap(),
    );
    let between = server
        .ok(
            "worktree_diff",
            json!({ "repo": "app", "branch": "a", "from": asked, "to": said }),
        )
        .await;
    let diff = between["diff"].as_str().unwrap();
    assert!(
        diff.contains("-fn sub() {}") && diff.contains("+fn sub() { add() }"),
        "{diff}"
    );
    // From the base, the first message's is everything up to then.
    let first = server
        .ok(
            "worktree_diff",
            json!({ "repo": "app", "branch": "a", "to": asked }),
        )
        .await;
    assert_eq!(first["from"], "main");
    assert!(first["diff"].as_str().unwrap().contains("+fn sub() {}"));

    // You reply about the line it changed, quoting it: the same thread.
    let followed = server
        .ok(
            "thread_say",
            json!({
                "thread": thread, "body": "call it with -b",
                "path": "src.rs", "lines": { "start": 1, "end": 1 }, "snapshot": said,
            }),
        )
        .await;
    let reply = &followed["messages"][2];
    assert_eq!(reply["quote"], "fn sub() { add() }");
    assert_eq!(reply["lines"], json!({ "start": 1, "end": 1 }));
    assert!(reply["snapshot"].is_string());
    let threads = server.ok("thread_ls", json!({})).await;
    assert_eq!(threads["threads"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_worker_s_diff_includes_what_it_committed_from_where_its_branch_forked() {
    // The repo has no remote, so nothing names a default branch: the
    // base is the main checkout's branch, never the worker's own HEAD.
    let (server, worker) = worker().await;
    let dir = Path::new(worker["path"].as_str().unwrap()).to_path_buf();
    fs::write(dir.join("committed.rs"), "fn one() {}\n").unwrap();
    commit_in(&dir, "one");
    fs::write(dir.join("loose.rs"), "fn two() {}\n").unwrap();

    let snap = server
        .ok("worktree_diff", json!({ "repo": "app", "branch": "a" }))
        .await;
    assert_eq!(snap["from"], "main");
    let diff = snap["diff"].as_str().unwrap();
    assert!(diff.contains("+fn one() {}"), "{diff}");
    assert!(diff.contains("+fn two() {}"), "{diff}");
}

#[tokio::test]
async fn a_comment_on_lines_is_quoted_given_to_the_agent_as_it_stops_and_answered_through_nit() {
    let (server, worker) = worker().await;
    let dir = Path::new(worker["path"].as_str().unwrap()).to_path_buf();
    fs::write(dir.join("src.rs"), "one\ntwo\nthree\n").unwrap();

    let snap = server
        .ok("worktree_diff", json!({ "repo": "app", "branch": "a" }))
        .await;
    assert!(snap["diff"].as_str().unwrap().contains("+two"), "{snap}");
    let made = server
        .ok(
            "thread_comment",
            json!({
                "repo": "app", "branch": "a", "body": "why two?",
                "path": "src.rs", "lines": { "start": 2, "end": 2 },
                "snapshot": snap["to"],
            }),
        )
        .await;
    assert_eq!(made["quote"], "two");
    assert_eq!(made["messages"][0]["author"], "you");
    let thread_id = id(&made).to_string();

    // The agent is working: it is given the thread as it stops, and kept
    // going with it.
    let stopped = stop(&server, &worker).await;
    assert!(hold(&stopped).contains(&thread_id), "{stopped}");
    assert_eq!(stopped["activity"], "working");
    assert_eq!(thread(&server, &thread_id).await["state"], "delivered");

    // It may not stop again without answering.
    let again = stop(&server, &worker).await;
    assert!(hold(&again).contains("not answered"), "{again}");

    let answered = server
        .as_agent(
            id(&worker),
            "thread_say",
            json!({ "thread": thread_id, "body": "two is the one that changed" }),
        )
        .await
        .unwrap();
    assert_eq!(answered["state"], "answered");
    assert_eq!(answered["messages"][1]["author"], "agent");
    let inbox = server.ok("inbox", json!({})).await;
    assert_eq!(inbox["threads"][0]["id"], thread_id.as_str());

    // Answered, it may stop; and once you have read it, it leaves the inbox.
    let done = stop(&server, &worker).await;
    assert!(done["hold"].is_null(), "{done}");
    assert_eq!(done["activity"], "idle");
    server
        .ok("thread_seen", json!({ "thread": thread_id }))
        .await;
    let inbox = server.ok("inbox", json!({})).await;
    assert_eq!(inbox["threads"], json!([]));
}

#[tokio::test]
async fn an_idle_agent_is_told_in_its_session_as_soon_as_a_thread_is_started() {
    let (server, worker) = worker().await;
    assert!(stop(&server, &worker).await["hold"].is_null());

    let made = server
        .ok(
            "thread_comment",
            json!({ "repo": "app", "branch": "a", "body": "how is it going?" }),
        )
        .await;
    assert!(made.get("path").is_none());
    let thread_id = id(&made).to_string();
    // It is typed in, then it is the agent's.
    for _ in 0..200 {
        let sent = &server.mux.sessions()[0].sent;
        let told = sent.iter().any(|line| line.contains(&thread_id));
        if told && thread(&server, &thread_id).await["state"] == "delivered" {
            return;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("the idle agent was never told: {:?}", server.mux.sessions());
}

#[tokio::test]
async fn a_message_reaches_an_idle_agent_at_once_whatever_its_subagent_does_but_a_prompt() {
    let (server, worker) = worker().await;
    let subagent =
        |activity: &str| json!({ "worker": id(&worker), "subagent": "s1", "activity": activity });
    let comment = |body: &str| json!({ "repo": "app", "branch": "a", "body": body });
    let typed = |thread: &str| {
        let sent = &server.mux.sessions()[0].sent;
        sent.iter().any(|line| line.contains(thread))
    };
    // In the agent's turn, its subagent's work is in the turn too.
    work(&server, &worker).await;
    let said = server.ok("worker_report", subagent("working")).await;
    assert_eq!(said["activity"], "working");

    assert!(stop(&server, &worker).await["hold"].is_null());
    let said = server.ok("worker_report", subagent("working")).await;
    assert_eq!(said["activity"], "idle");
    let first = server.ok("thread_comment", comment("still there?")).await;
    for _ in 0..200 {
        if typed(id(&first)) {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    assert!(typed(id(&first)), "{:?}", server.mux.sessions());

    // Typed at a permission prompt, it would answer the prompt.
    let said = server.ok("worker_report", subagent("waiting")).await;
    assert_eq!(said["activity"], "waiting");
    let second = server.ok("thread_comment", comment("and now?")).await;
    sleep(Duration::from_millis(500)).await;
    assert!(!typed(id(&second)), "typed into a permission prompt");

    // Once the prompt is answered nothing else says so: it is given then.
    let said = server.ok("worker_report", subagent("working")).await;
    assert_eq!(said["activity"], "idle");
    for _ in 0..200 {
        if typed(id(&second)) {
            return;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("never told: {:?}", server.mux.sessions());
}

#[tokio::test]
async fn a_thread_that_cannot_be_typed_in_waits_untouched_and_is_given_at_the_agent_s_stop() {
    let (server, worker) = worker().await;
    assert!(stop(&server, &worker).await["hold"].is_null());
    server.mux.deafen("window not found");

    let made = server
        .ok(
            "thread_comment",
            json!({ "repo": "app", "branch": "a", "body": "how is it going?" }),
        )
        .await;
    let thread_id = id(&made).to_string();
    // Long enough for the delivery, and its retries, to have run.
    sleep(Duration::from_secs(3)).await;
    let waiting = thread(&server, &thread_id).await;
    assert_eq!(waiting["state"], "pending");
    assert_eq!(waiting["history"].as_array().unwrap().len(), 1, "{waiting}");

    // The agent stops (it was not idle after all): it is given it then.
    work(&server, &worker).await;
    assert!(hold(&stop(&server, &worker).await).contains(&thread_id));
    let given = thread(&server, &thread_id).await;
    assert_eq!(given["state"], "delivered");
    let history: Vec<&str> = given["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["to"].as_str().unwrap())
        .collect();
    assert_eq!(history, ["pending", "delivered"]);
}

#[tokio::test]
async fn an_agent_that_will_not_answer_is_held_a_few_times_then_nit_hands_it_to_you() {
    let (server, worker) = worker().await;
    let made = server
        .ok(
            "thread_comment",
            json!({ "repo": "app", "branch": "a", "body": "rename it" }),
        )
        .await;
    let thread_id = id(&made).to_string();
    assert!(hold(&stop(&server, &worker).await).contains(&thread_id));
    for _ in 0..3 {
        assert!(hold(&stop(&server, &worker).await).contains("not answered"));
    }

    let let_go = stop(&server, &worker).await;
    assert!(let_go["hold"].is_null(), "{let_go}");
    let handed_back = thread(&server, &thread_id).await;
    assert_eq!(handed_back["state"], "answered");
    assert_eq!(handed_back["messages"][1]["author"], "nit");
    // Who handed it back is in its history.
    let last = handed_back["history"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(
        (&last["to"], &last["by"]),
        (&json!("answered"), &json!("nit"))
    );
    let inbox = server.ok("inbox", json!({})).await;
    assert_eq!(inbox["threads"][0]["id"], thread_id.as_str());
}

#[tokio::test]
async fn a_review_is_held_until_sent_then_given_whole_and_each_thread_answered_on_its_own() {
    let (server, worker) = worker().await;
    let dir = Path::new(worker["path"].as_str().unwrap()).to_path_buf();
    let worker_s = json!({ "repo": "app", "branch": "a" });
    assert!(server.ok("review_find", worker_s.clone()).await["review"].is_null());
    let review = server.ok("review_start", worker_s.clone()).await;
    let comment =
        |body: &str| json!({ "repo": "app", "branch": "a", "body": body, "path": "README.md" });
    let first = server.ok("thread_comment", comment("say hi")).await;
    let second = server.ok("thread_comment", comment("and bye")).await;
    assert_eq!(first["review"], review["id"]);
    let found = server.ok("review_find", worker_s.clone()).await;
    assert_eq!(found["review"]["id"], review["id"]);

    // Held while it is written.
    assert!(stop(&server, &worker).await["hold"].is_null());

    // Sent while the agent works, it is given whole at its next stop.
    work(&server, &worker).await;
    let sent = server
        .ok("review_send", json!({ "review": review["id"] }))
        .await;
    assert_eq!(sent["state"], "sent");
    assert_eq!(sent["threads"], json!([first["id"], second["id"]]));
    assert!(server.ok("review_find", worker_s.clone()).await["review"].is_null());
    let listed = server.ok("review_ls", worker_s).await;
    assert_eq!(listed["reviews"][0]["id"], review["id"], "{listed}");
    assert_eq!(listed["reviews"][0]["state"], "sent");
    let given = stop(&server, &worker).await;
    assert!(hold(&given).contains("2 threads"), "{given}");
    assert!(hold(&given).contains(id(&first)) && hold(&given).contains(id(&second)));

    // Each is answered on its own: one with the commit that did it, by a
    // short id, the other not acted on.
    fs::write(dir.join("README.md"), "hi\n").unwrap();
    let full = commit_in(&dir, "say hi");
    let close = |thread: &str, outcome: &str, reason: &str| json!({ "thread": thread, "outcome": outcome, "reason": reason });
    let mut resolving = close(id(&first), "resolved", "it says hi");
    resolving["commit"] = json!(&full[..7]);
    let resolved = server
        .as_agent(id(&worker), "thread_close", resolving)
        .await
        .unwrap();
    assert_eq!(resolved["state"], "resolved");
    assert_eq!(resolved["addressed_by"], full.as_str());
    let ignored = server
        .as_agent(
            id(&worker),
            "thread_close",
            close(id(&second), "ignored", "bye is for later"),
        )
        .await
        .unwrap();
    assert_eq!(ignored["state"], "ignored");
    assert!(stop(&server, &worker).await["hold"].is_null());

    // A closed thread is yours to reopen, not the agent's to answer again.
    let refused = server
        .as_agent(
            id(&worker),
            "thread_say",
            json!({ "thread": id(&second), "body": "more" }),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("ignored"), "{refused}");
    // Reopened while the agent works, it is given at its next stop (to
    // an idle one it would be typed at once).
    work(&server, &worker).await;
    let reopened = server
        .ok(
            "thread_say",
            json!({ "thread": id(&second), "body": "no, do it now" }),
        )
        .await;
    assert_eq!(reopened["state"], "pending");
    assert!(hold(&stop(&server, &worker).await).contains(id(&second)));
}

#[tokio::test]
async fn a_thread_for_a_worker_whose_session_ended_starts_it_again_in_the_same_session() {
    let (server, _worker) = worker().await;
    let before = server.settled("app", "a").await;
    let harness_session = before["harness_session"].as_str().unwrap().to_string();
    let session = server.mux.sessions()[0].id.clone();
    server.mux.end(&session);

    let made = server
        .ok(
            "thread_comment",
            json!({ "repo": "app", "branch": "a", "body": "pick this back up" }),
        )
        .await;
    let thread_id = id(&made).to_string();
    for _ in 0..200 {
        let sessions = server.mux.sessions();
        if let Some(new) = sessions.get(1) {
            assert!(new.command.contains(&thread_id), "{}", new.command);
            // The stand-in never writes its session, so it is started
            // again under the same id: still the same worker.
            assert!(
                new.command
                    .contains(&format!("--session-id '{harness_session}'")),
                "{}",
                new.command
            );
            assert_eq!(thread(&server, &thread_id).await["state"], "delivered");
            let now = server.settled("app", "a").await;
            assert_eq!(now["state"], "running", "{now}");
            return;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("the worker was not started again");
}

#[tokio::test]
async fn threads_are_kept_when_their_worktree_is_removed() {
    let (server, _worker) = worker().await;
    server
        .ok(
            "thread_comment",
            json!({ "repo": "app", "branch": "a", "body": "kept" }),
        )
        .await;
    server
        .ok(
            "worktree_rm",
            json!({ "repo": "app", "branch": "a", "force": true }),
        )
        .await;
    let listed = server
        .ok("thread_ls", json!({ "repo": "app", "branch": "a" }))
        .await;
    assert_eq!(listed["threads"].as_array().unwrap().len(), 1);
    assert!(listed["threads"][0].get("worktree").is_none());
}

#[tokio::test]
async fn a_comment_on_lines_needs_a_snapshot_with_those_lines_in_it() {
    let (server, _worker) = worker().await;
    let on = |extra: Value| {
        let mut params = json!({ "repo": "app", "branch": "a", "body": "x" });
        params
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        params
    };
    let lines = json!({ "start": 1, "end": 1 });
    let refused = server
        .refused(
            "thread_comment",
            on(json!({ "path": "README.md", "lines": lines })),
        )
        .await;
    assert!(refused.contains("snapshot"), "{refused}");
    let snap = server
        .ok("worktree_diff", json!({ "repo": "app", "branch": "a" }))
        .await;
    let refused = server
        .refused(
            "thread_comment",
            on(json!({
                "path": "README.md", "lines": { "start": 5, "end": 9 },
                "snapshot": snap["to"],
            })),
        )
        .await;
    assert!(refused.contains("not in snapshot"), "{refused}");
    let refused = server
        .refused("thread_comment", on(json!({ "path": "../elsewhere" })))
        .await;
    assert!(refused.contains("not a path inside"), "{refused}");
}

#[tokio::test]
async fn who_calls_decides_who_said_it_and_the_agent_must_say_why_it_closes() {
    let (server, worker) = worker().await;
    let made = server
        .ok(
            "thread_comment",
            json!({ "repo": "app", "branch": "a", "body": "why?" }),
        )
        .await;
    let thread = id(&made).to_string();

    // The same procedure: from the agent, its answer; from you, yours.
    let answered = server
        .as_agent(
            id(&worker),
            "thread_say",
            json!({ "thread": thread, "body": "because" }),
        )
        .await
        .unwrap();
    assert_eq!(answered["messages"][1]["author"], "agent");
    assert_eq!(answered["state"], "answered");
    let said = server
        .ok("thread_say", json!({ "thread": thread, "body": "fine" }))
        .await;
    assert_eq!(said["messages"][2]["author"], "you");

    let silent = json!({ "thread": thread, "outcome": "resolved" });
    let refused = server
        .as_agent(id(&worker), "thread_close", silent.clone())
        .await
        .unwrap_err();
    assert!(refused.contains("reason"), "{refused}");
    let mut named = silent;
    named["commit"] = json!("abc1234");
    let refused = server.refused("thread_close", named).await;
    assert!(refused.contains("agent's to name"), "{refused}");
    let closed = server
        .ok(
            "thread_close",
            json!({ "thread": thread, "outcome": "ignored" }),
        )
        .await;
    assert_eq!(closed["state"], "ignored");
}

#[tokio::test]
async fn threads_are_listed_by_repo_as_the_tui_reads_them() {
    let (server, _worker) = worker().await;
    server
        .ok(
            "thread_comment",
            json!({ "repo": "app", "branch": "a", "body": "why?" }),
        )
        .await;
    let listed = server.ok("thread_ls", json!({ "repo": "app" })).await;
    assert_eq!(listed["threads"].as_array().unwrap().len(), 1);
    let none = server.ok("thread_ls", json!({ "repo": "other" })).await;
    assert_eq!(none["threads"], json!([]));
    let refused = server.refused("thread_ls", json!({ "branch": "a" })).await;
    assert!(refused.contains("give both"), "{refused}");
}

#[tokio::test]
async fn a_thread_s_state_is_what_its_history_reduces_to_through_every_change() {
    let (server, worker) = worker().await;
    let agent = id(&worker).to_string();
    let made = server
        .ok(
            "thread_comment",
            json!({ "repo": "app", "branch": "a", "body": "why?" }),
        )
        .await;
    let thread = id(&made).to_string();

    stop(&server, &worker).await; // given to the agent at its stop
    let say = |body: &str| json!({ "thread": thread, "body": body });
    server
        .as_agent(&agent, "thread_say", say("because"))
        .await
        .unwrap();
    server.ok("thread_say", say("are you sure?")).await;
    stop(&server, &worker).await;
    let close = json!({ "thread": thread, "outcome": "resolved", "reason": "yes" });
    server
        .as_agent(&agent, "thread_close", close)
        .await
        .unwrap();
    server.ok("thread_say", say("one more thing")).await; // reopened by you
    let ignore = json!({ "thread": thread, "outcome": "ignored" });
    let last = server.ok("thread_close", ignore).await;

    let history: Vec<(String, String)> = last["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["to"].as_str().unwrap().to_string(),
                e["by"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let history: Vec<(&str, &str)> = history
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    assert_eq!(
        history,
        [
            ("pending", "you"),
            ("delivered", "nit"),
            ("answered", "agent"),
            ("pending", "you"),
            ("delivered", "nit"),
            ("resolved", "agent"),
            ("pending", "you"),
            ("ignored", "you"),
        ]
    );
    // Each change starts where the last ended, and they reduce to its state.
    let chain: Vec<(Option<ThreadState>, ThreadState)> = last["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                serde_json::from_value(e["from"].clone()).unwrap(),
                serde_json::from_value(e["to"].clone()).unwrap(),
            )
        })
        .collect();
    assert_eq!(reduce(&chain), Some(ThreadState::Ignored));
    assert_eq!(last["state"], "ignored");
}

#[tokio::test]
async fn a_review_thrown_away_takes_what_was_held_in_it_and_nothing_reaches_the_agent() {
    let (server, worker) = worker().await;
    let worker_s = json!({ "repo": "app", "branch": "a" });
    let review = server.ok("review_start", worker_s.clone()).await;
    let comment =
        json!({ "repo": "app", "branch": "a", "body": "never mind", "path": "README.md" });
    server.ok("thread_comment", comment).await;

    let discarded = server
        .ok("review_discard", json!({ "review": review["id"] }))
        .await;
    assert_eq!(discarded["threads"], 1);
    assert!(server.ok("review_find", worker_s.clone()).await["review"].is_null());
    let listed = server.ok("thread_ls", json!({})).await;
    assert_eq!(listed["threads"], json!([]), "{listed}");
    assert!(stop(&server, &worker).await["hold"].is_null());

    // A sent one can't be.
    let review = server.ok("review_start", worker_s).await;
    let comment = json!({ "repo": "app", "branch": "a", "body": "this one", "path": "README.md" });
    server.ok("thread_comment", comment).await;
    server
        .ok("review_send", json!({ "review": review["id"] }))
        .await;
    let refused = server
        .call("review_discard", json!({ "review": review["id"] }))
        .await;
    assert!(refused.to_string().contains("sent already"), "{refused}");
}
