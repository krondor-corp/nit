//! What a worker's agent says, read from its harness's transcript as its
//! hooks report, through the real router; and the transcript kept when
//! its session ends.

mod common;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::timeout;

use common::Server;
use nit_api::events::Change;
use nit_api::workers::StepKind;

async fn with_repo() -> Server {
    let server =
        Server::with_linear_key("http://127.0.0.1:9/graphql", Some("lin_api_unused_key")).await;
    let path = server.git_repo("app");
    server.register("app", &path).await;
    server
}

/// A worker on `a`, started: its id.
async fn worker(server: &Server) -> String {
    server
        .ok("worker_spawn", json!({ "repo": "app", "branch": "a" }))
        .await;
    let worker = server.settled("app", "a").await;
    worker["id"].as_str().unwrap().to_string()
}

/// Where a session's transcript is, as Claude Code keeps one.
fn transcript(server: &Server, session: &str) -> PathBuf {
    let dir = server.dir.path().join("claude/projects/app");
    fs::create_dir_all(&dir).unwrap();
    dir.join(format!("{session}.jsonl"))
}

/// Add `text` to the transcript, as its harness appends it.
fn append(path: &Path, text: &str) {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

fn said(uuid: &str, text: &str) -> String {
    format!(
        "{}\n",
        json!({
            "type": "assistant", "uuid": uuid, "sessionId": "s1",
            "timestamp": "2026-12-16T10:00:00.000Z",
            "message": {
                "id": format!("msg_{uuid}"), "model": "claude-opus-5-5", "role": "assistant",
                "content": [{ "type": "text", "text": text }],
                "usage": { "input_tokens": 3, "output_tokens": 40,
                           "cache_creation_input_tokens": 100, "cache_read_input_tokens": 2000 },
            },
        })
    )
}

fn tool_use(uuid: &str, call: &str, command: &str) -> String {
    format!(
        "{}\n",
        json!({
            "type": "assistant", "uuid": uuid, "sessionId": "s1",
            "message": {
                "id": format!("msg_{uuid}"), "model": "claude-opus-5-5", "role": "assistant",
                "content": [{ "type": "tool_use", "id": call, "name": "Bash",
                              "input": { "command": command } }],
                "usage": { "input_tokens": 1, "output_tokens": 5 },
            },
        })
    )
}

fn tool_result(uuid: &str, call: &str, content: &str) -> String {
    format!(
        "{}\n",
        json!({
            "type": "user", "uuid": uuid, "sessionId": "s1",
            "message": { "role": "user", "content": [
                { "type": "tool_result", "tool_use_id": call, "content": content },
            ]},
        })
    )
}

/// What `nit hook` sends: what the agent is doing, the step its hook was
/// given, and where its transcript is.
async fn report(server: &Server, worker: &str, step: Value, transcript: &Path) {
    let report = json!({
        "worker": worker, "activity": "working", "step": step,
        "transcript": transcript.to_string_lossy(),
    });
    server.ok("worker_report", report).await;
}

async fn steps(server: &Server) -> Vec<Value> {
    let read = server
        .ok("worker_steps", json!({ "repo": "app", "branch": "a" }))
        .await;
    read["steps"].as_array().unwrap().clone()
}

fn kinds(steps: &[Value]) -> Vec<&str> {
    steps.iter().map(|s| s["kind"].as_str().unwrap()).collect()
}

/// Where nit keeps a worker's transcript once its session ends.
fn kept(server: &Server, worker: &str, session: &str) -> PathBuf {
    server
        .state
        .paths
        .transcripts_dir()
        .join(worker)
        .join(format!("{session}.jsonl"))
}

#[tokio::test]
async fn what_the_agent_says_is_kept_whole_in_order_with_its_tool_calls() {
    let server = with_repo().await;
    let id = worker(&server).await;
    let path = transcript(&server, "s1");

    report(
        &server,
        &id,
        json!({ "kind": "prompt", "text": "fix it", "session": "s1" }),
        &path,
    )
    .await;
    // It says what it will do, then runs a command: the hook reports the
    // call after the transcript has both.
    append(
        &path,
        &said("u1", "I'll run the checks.\nThen fix what fails."),
    );
    append(&path, &tool_use("u2", "toolu_1", "make check"));
    let call = json!({
        "kind": "tool", "tool": "Bash", "subject": "make check", "status": "running",
        "input": { "command": "make check" }, "session": "s1", "tool_use_id": "toolu_1",
    });
    report(&server, &id, call, &path).await;
    append(&path, &tool_result("u3", "toolu_1", "ok"));
    let output = json!({ "stdout": "ok", "stderr": "" });
    let ended = json!({
        "kind": "tool", "tool": "Bash", "status": "ok", "input": { "command": "make check" },
        "output": output, "session": "s1", "tool_use_id": "toolu_1",
    });
    report(&server, &id, ended, &path).await;
    append(&path, &said("u4", "All green."));
    report(
        &server,
        &id,
        json!({ "kind": "stopped", "session": "s1" }),
        &path,
    )
    .await;

    let kept = steps(&server).await;
    assert_eq!(kinds(&kept), ["prompt", "said", "tool", "said", "stopped"]);
    assert_eq!(
        kept[1]["text"],
        "I'll run the checks.\nThen fix what fails."
    );
    assert_eq!(kept[1]["subject"], "I'll run the checks.");
    // One step for the call, the hook's fuller record of its result.
    assert_eq!(kept[2]["status"], "ok");
    assert_eq!(kept[2]["output"], output);
    assert_eq!(kept[3]["text"], "All green.");

    // What each message cost is kept beside.
    let (messages, output_tokens): (i64, i64) =
        sqlx::query_as("SELECT COUNT(*), SUM(output_tokens) FROM token_usage")
            .fetch_one(&*server.state.db)
            .await
            .unwrap();
    assert_eq!((messages, output_tokens), (3, 85));
}

#[tokio::test]
async fn a_tool_call_whose_hooks_were_lost_is_read_from_the_transcript() {
    let server = with_repo().await;
    let id = worker(&server).await;
    let path = transcript(&server, "s1");
    append(&path, &tool_use("u1", "toolu_1", "cargo test"));
    append(&path, &tool_result("u2", "toolu_1", "test result: ok"));
    report(
        &server,
        &id,
        json!({ "kind": "stopped", "session": "s1" }),
        &path,
    )
    .await;

    let kept = steps(&server).await;
    assert_eq!(kinds(&kept), ["tool", "stopped"]);
    assert_eq!(kept[0]["tool"], "Bash");
    assert_eq!(kept[0]["subject"], "cargo test");
    assert_eq!(kept[0]["status"], "ok");
    assert_eq!(kept[0]["output"], "test result: ok");
}

#[tokio::test]
async fn a_line_that_cannot_be_read_is_skipped_and_one_half_written_waits() {
    let server = with_repo().await;
    let id = worker(&server).await;
    let path = transcript(&server, "s1");
    let whole = said("u2", "after the bad line");
    let (start, rest) = whole.split_at(20);
    append(&path, "{not json\n");
    append(&path, &said("u1", "before"));
    append(&path, start);
    report(&server, &id, json!({ "kind": "stopped" }), &path).await;
    append(&path, rest);
    report(&server, &id, json!({ "kind": "stopped" }), &path).await;
    // Read again from nothing new, nothing is kept twice.
    report(&server, &id, json!({ "kind": "stopped" }), &path).await;

    let kept = steps(&server).await;
    let said: Vec<&str> = kept
        .iter()
        .filter(|s| s["kind"] == "said")
        .map(|s| s["text"].as_str().unwrap())
        .collect();
    assert_eq!(said, ["before", "after the bad line"]);
}

#[tokio::test]
async fn a_transcript_rewritten_shorter_is_read_again_without_keeping_anything_twice() {
    let server = with_repo().await;
    let id = worker(&server).await;
    let path = transcript(&server, "s1");
    append(&path, &said("u1", "one"));
    append(&path, &said("u2", "two"));
    report(&server, &id, json!({ "kind": "stopped" }), &path).await;
    fs::write(&path, said("u1", "one")).unwrap();
    report(&server, &id, json!({ "kind": "stopped" }), &path).await;
    let kept = steps(&server).await;
    assert_eq!(kinds(&kept), ["said", "said", "stopped", "stopped"]);
}

#[tokio::test]
async fn the_transcript_is_kept_for_good_when_the_worktree_is_removed() {
    let server = with_repo().await;
    let id = worker(&server).await;
    let path = transcript(&server, "s1");
    append(&path, &said("u1", "done"));
    report(&server, &id, json!({ "kind": "stopped" }), &path).await;
    append(&path, &said("u2", "one more thing"));

    server
        .ok(
            "worktree_rm",
            json!({ "repo": "app", "branch": "a", "force": true }),
        )
        .await;
    // The harness may clean up its own; nit's copy stays.
    fs::remove_file(&path).unwrap();
    let copy = kept(&server, &id, "s1");
    let text = fs::read_to_string(&copy).unwrap();
    assert!(text.contains("one more thing"), "{text}");
    // What it said last, after its last hook, was read as it ended.
    let said: Vec<String> = steps(&server)
        .await
        .iter()
        .filter(|s| s["kind"] == "said")
        .map(|s| s["text"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(said, ["done", "one more thing"]);
}

#[tokio::test]
async fn the_transcript_is_kept_when_the_session_exits() {
    let server = with_repo().await;
    let id = worker(&server).await;
    let path = transcript(&server, "s1");
    append(&path, &said("u1", "bye"));
    report(&server, &id, json!({ "kind": "stopped" }), &path).await;
    assert!(!kept(&server, &id, "s1").exists());

    let session = server.mux.sessions()[0].id.clone();
    server.mux.end(&session);
    let listed = server.ok("worktree_ls", json!({ "repo": "app" })).await;
    assert_eq!(listed["worktrees"][0]["state"], "exited");
    assert!(kept(&server, &id, "s1").exists());
}

#[tokio::test]
async fn a_new_session_s_transcript_is_read_from_its_start_and_the_old_one_kept() {
    let server = with_repo().await;
    let id = worker(&server).await;
    let first = transcript(&server, "s1");
    append(&first, &said("u1", "first"));
    report(&server, &id, json!({ "kind": "stopped" }), &first).await;
    let second = transcript(&server, "s2");
    append(&second, &said("u2", "second"));
    report(&server, &id, json!({ "kind": "stopped" }), &second).await;

    assert!(kept(&server, &id, "s1").exists());
    let said: Vec<String> = steps(&server)
        .await
        .iter()
        .filter(|s| s["kind"] == "said")
        .map(|s| s["text"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(said, ["first", "second"]);
}

#[tokio::test]
async fn what_an_agent_says_is_heard_as_a_step_as_it_is_read() {
    let server = with_repo().await;
    let id = worker(&server).await;
    let path = transcript(&server, "s1");
    append(&path, &said("u1", "Looking at it."));
    let mut listener = server.state.db.changes().listen();
    server
        .ok(
            "worker_report",
            json!({ "worker": id, "activity": "working", "transcript": path }),
        )
        .await;
    loop {
        let change = timeout(Duration::from_secs(5), listener.next())
            .await
            .expect("heard within the time");
        if let Some(Change::Step { step, .. }) = change {
            assert_eq!(step.step.kind, StepKind::Said);
            assert_eq!(step.step.text.as_deref(), Some("Looking at it."));
            return;
        }
    }
}
