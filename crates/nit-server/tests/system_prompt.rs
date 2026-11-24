//! The system prompt through the real router: what every worker's agent is
//! told first, read, changed, and given to a worker.

mod common;

use std::fs;

use serde_json::json;

use common::Server;

/// The system prompt file a worker's session was given, as it was written.
fn given(server: &Server, id: &str) -> String {
    let file = server
        .state
        .place
        .data_dir
        .join("workers")
        .join(format!("{id}.prompt.md"));
    fs::read_to_string(file).unwrap()
}

#[tokio::test]
async fn a_worker_is_told_where_it_is_by_the_prompt_nit_ships() {
    let server = Server::new().await;
    let path = server.git_repo("app");
    server
        .ok("repo_add", json!({ "name": "app", "path": path }))
        .await;

    let shipped = server.ok("prompt_get", json!({})).await;
    assert_eq!(shipped["shipped"], true);
    assert!(shipped["text"].as_str().unwrap().contains("{worktree}"));

    server
        .ok("worker_spawn", json!({ "repo": "app", "branch": "fix/a" }))
        .await;
    let worker = server.settled("app", "fix/a").await;
    let told = given(&server, worker["id"].as_str().unwrap());
    assert!(told.contains("- Repository: app"), "{told}");
    assert!(told.contains("- Branch: fix/a"), "{told}");
    assert!(told.contains(worker["path"].as_str().unwrap()), "{told}");
    assert!(told.contains("- Linear issue: none"), "{told}");
    // The session reads that file into its system prompt.
    let command = &server.mux.sessions()[0].command;
    assert!(command.contains(".prompt.md')\""), "{command}");

    // It goes with the worktree.
    let rm = json!({ "repo": "app", "branch": "fix/a" });
    server.ok("worktree_rm", rm).await;
    let left = server.state.place.data_dir.join("workers");
    assert_eq!(fs::read_dir(left).unwrap().count(), 0);
}

#[tokio::test]
async fn the_account_s_own_prompt_is_what_the_next_worker_gets() {
    let server = Server::new().await;
    let path = server.git_repo("app");
    server
        .ok("repo_add", json!({ "name": "app", "path": path }))
        .await;

    let before = server.call("prompt_get", json!({})).await["result"].clone();
    let mine = "You are in {repo} on {branch}. Ask before deleting anything.";
    let saved = server
        .call(
            "prompt_set",
            json!({ "text": mine, "expect_revision": before["revision"] }),
        )
        .await["result"]
        .clone();
    assert_eq!(saved["shipped"], false);
    assert_eq!(saved["text"], mine);

    server
        .ok("worker_spawn", json!({ "repo": "app", "branch": "a" }))
        .await;
    let worker = server.settled("app", "a").await;
    assert_eq!(
        given(&server, worker["id"].as_str().unwrap()),
        "You are in app on a. Ask before deleting anything."
    );

    // An edit made against text that is no longer there is refused.
    let stale = server
        .call(
            "prompt_set",
            json!({ "text": "x", "expect_revision": before["revision"] }),
        )
        .await;
    let message = stale["error"]["message"].as_str().unwrap();
    assert!(message.contains("changed since it was read"), "{message}");

    let reset = server.call("prompt_reset", json!({})).await["result"].clone();
    assert_eq!(reset["shipped"], true);
    assert_eq!(reset["text"], before["text"]);
}

#[tokio::test]
async fn a_prompt_nit_cannot_fill_in_is_refused() {
    let server = Server::new().await;

    let unknown = server
        .call("prompt_set", json!({ "text": "You are on {planet}." }))
        .await;
    let message = unknown["error"]["message"].as_str().unwrap();
    assert!(message.contains("`{planet}`"), "{message}");
    assert!(!server.state.place.system_prompt_file.exists());
}
