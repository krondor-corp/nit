//! Steps through the real router: what a worker's agent did, as its
//! hooks report it, kept whole and for good, and read back.

mod common;

use serde_json::{json, Value};

use common::Server;

/// A server started with a Linear key, and a repo `app` registered.
async fn with_repo(linear_key: &str) -> Server {
    let server = Server::with_linear_key("http://127.0.0.1:9/graphql", Some(linear_key)).await;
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

/// What `nit hook` sends for a hook that was given `step`.
async fn report(server: &Server, worker: &str, activity: Option<&str>, step: Value) -> Value {
    let mut report = json!({ "worker": worker, "step": step });
    if let Some(activity) = activity {
        report["activity"] = json!(activity);
    }
    server.ok("worker_report", report).await
}

async fn steps(server: &Server, params: Value) -> Vec<Value> {
    let mut params = params;
    params["repo"] = json!("app");
    params["branch"] = json!("a");
    let read = server.ok("worker_steps", params).await;
    read["steps"].as_array().unwrap().clone()
}

/// The workers, as a card shows each.
async fn card(server: &Server) -> Value {
    let listed = server
        .ok("worktree_ls", json!({ "repo": "app", "agents": true }))
        .await;
    listed["worktrees"][0].clone()
}

#[tokio::test]
async fn a_tool_call_is_one_step_running_from_its_start_until_its_end() {
    let server = with_repo("lin_api_unused_key").await;
    let id = worker(&server).await;

    report(
        &server,
        &id,
        Some("working"),
        json!({ "kind": "prompt", "subject": "fix it", "text": "fix it\nplease", "session": "s1" }),
    )
    .await;
    let input = json!({ "command": "make check", "timeout": 600 });
    report(
        &server,
        &id,
        Some("working"),
        json!({
            "kind": "tool", "tool": "Bash", "subject": "make check", "status": "running",
            "input": input, "session": "s1", "tool_use_id": "toolu_1",
        }),
    )
    .await;

    // The card shows what it is doing now, without the call's input.
    let shown = card(&server).await;
    assert_eq!(shown["activity"], "working");
    assert_eq!(shown["step"]["tool"], "Bash");
    assert_eq!(shown["step"]["subject"], "make check");
    assert_eq!(shown["step"]["status"], "running");
    assert!(shown["step"].get("input").is_none(), "{shown}");

    let output = json!({ "stdout": "ok", "stderr": "" });
    report(
        &server,
        &id,
        Some("working"),
        json!({
            "kind": "tool", "tool": "Bash", "subject": "make check", "status": "ok",
            "input": input, "output": output, "session": "s1", "tool_use_id": "toolu_1",
        }),
    )
    .await;
    report(
        &server,
        &id,
        Some("idle"),
        json!({ "kind": "stopped", "session": "s1" }),
    )
    .await;

    let kept = steps(&server, json!({})).await;
    let kinds: Vec<&str> = kept.iter().map(|s| s["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["prompt", "tool", "stopped"]);
    assert_eq!(kept[0]["text"], "fix it\nplease");
    let call = &kept[1];
    assert_eq!(call["status"], "ok");
    assert_eq!(call["input"], input);
    assert_eq!(call["output"], output);
    assert_eq!(call["tool_use_id"], "toolu_1");
    assert!(call["ended_at"].is_string(), "{call}");

    // After one already read, only what came since.
    let since = steps(&server, json!({ "after": kept[1]["seq"] })).await;
    assert_eq!(since.len(), 1);
    assert_eq!(since[0]["kind"], "stopped");
    // The newest, as many as asked for.
    let newest = steps(&server, json!({ "limit": 2 })).await;
    let kinds: Vec<&str> = newest.iter().map(|s| s["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["tool", "stopped"]);
}

#[tokio::test]
async fn steps_are_read_back_from_one_and_briefly_for_showing() {
    let server = with_repo("lin_api_unused_key").await;
    let id = worker(&server).await;
    for n in 1..=4 {
        report(
            &server,
            &id,
            Some("working"),
            json!({
                "kind": "tool", "tool": "Bash", "subject": n.to_string(), "status": "ok",
                "input": { "command": n.to_string() }, "output": { "stdout": "" },
                "tool_use_id": format!("toolu_{n}"),
            }),
        )
        .await;
    }
    let newest = steps(&server, json!({ "limit": 1, "brief": true })).await;
    assert_eq!(newest[0]["subject"], "4");
    assert!(newest[0].get("input").is_none() && newest[0].get("output").is_none());

    // The ones just before it, oldest first.
    let before = steps(&server, json!({ "before": newest[0]["seq"], "limit": 2 })).await;
    let subjects: Vec<&str> = before
        .iter()
        .map(|s| s["subject"].as_str().unwrap())
        .collect();
    assert_eq!(subjects, ["2", "3"]);
    assert_eq!(before[0]["input"]["command"], "2");
}

#[tokio::test]
async fn a_tool_call_whose_start_was_not_heard_is_kept_when_it_ends() {
    let server = with_repo("lin_api_unused_key").await;
    let id = worker(&server).await;
    report(
        &server,
        &id,
        Some("working"),
        json!({
            "kind": "tool", "tool": "Bash", "status": "failed", "tool_use_id": "toolu_9",
            "input": { "command": "false" }, "output": { "error": "Exit code 1" },
        }),
    )
    .await;
    let kept = steps(&server, json!({})).await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["status"], "failed");
    assert_eq!(kept[0]["input"], json!({ "command": "false" }));
}

#[tokio::test]
async fn a_compaction_is_a_step_that_leaves_what_the_agent_is_doing_alone() {
    let server = with_repo("lin_api_unused_key").await;
    let id = worker(&server).await;
    report(&server, &id, Some("idle"), json!({ "kind": "stopped" })).await;
    let said = report(
        &server,
        &id,
        None,
        json!({ "kind": "compacted", "subject": "manual" }),
    )
    .await;
    assert_eq!(said["activity"], "idle");
    let shown = card(&server).await;
    assert_eq!(shown["activity"], "idle");
    assert_eq!(shown["step"]["kind"], "compacted");
}

#[tokio::test]
async fn secrets_the_daemon_knows_are_never_kept() {
    let key = "lin_api_0123456789abcdef";
    let server = with_repo(key).await;
    let id = worker(&server).await;
    report(
        &server,
        &id,
        Some("working"),
        json!({
            "kind": "tool", "tool": "Bash", "subject": format!("echo {key}"), "status": "ok",
            "input": { "command": format!("echo {key}") },
            "output": { "stdout": format!("{key}\n") },
            "tool_use_id": "toolu_1",
        }),
    )
    .await;
    let kept = steps(&server, json!({})).await;
    let text = kept[0].to_string();
    assert!(!text.contains(key), "{text}");
    assert_eq!(kept[0]["subject"], "echo [scrubbed by nit]");
    assert_eq!(kept[0]["output"]["stdout"], "[scrubbed by nit]\n");
}

#[tokio::test]
async fn an_output_past_the_cap_is_cut_and_says_how_big_it_was() {
    let server = with_repo("lin_api_unused_key").await;
    let id = worker(&server).await;
    let log = "x".repeat(2 * 1024 * 1024);
    let output = json!({ "stdout": log });
    report(
        &server,
        &id,
        Some("working"),
        json!({
            "kind": "tool", "tool": "Bash", "status": "ok", "tool_use_id": "toolu_1",
            "input": { "command": "cargo test" }, "output": output,
        }),
    )
    .await;
    let kept = steps(&server, json!({})).await;
    let cut = kept[0]["output"].as_str().unwrap();
    assert_eq!(cut.len(), 1024 * 1024);
    assert!(cut.starts_with("{\"stdout\":\"xxx"), "{}", &cut[..20]);
    assert_eq!(kept[0]["output_size"], output.to_string().len());
    assert!(kept[0].get("input_size").is_none());
}

#[tokio::test]
async fn a_worker_s_steps_outlive_its_worktree() {
    let server = with_repo("lin_api_unused_key").await;
    let id = worker(&server).await;
    report(
        &server,
        &id,
        Some("working"),
        json!({ "kind": "prompt", "text": "go" }),
    )
    .await;
    server
        .ok(
            "worktree_rm",
            json!({ "repo": "app", "branch": "a", "force": true }),
        )
        .await;
    let kept = steps(&server, json!({})).await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["text"], "go");
}
