//! The briefing through the real router: what every worker's agent is
//! told first, read, changed, and given to a worker.

mod common;

use std::fs;

use serde_json::json;

use common::Server;

/// The briefing file a worker's session was given, as it was written.
fn given(server: &Server, id: &str) -> String {
    let file = server
        .state
        .place
        .data_dir
        .join("workers")
        .join(format!("{id}.briefing.md"));
    fs::read_to_string(file).unwrap()
}

#[tokio::test]
async fn a_worker_is_told_where_it_is_by_the_briefing_nit_ships() {
    let server = Server::new().await;
    let key = server.key("laptop").await;
    let path = server.git_repo("app");
    server
        .ok(&key, "repo_add", json!({ "name": "app", "path": path }))
        .await;

    let shipped = server.ok(&key, "briefing_get", json!({})).await;
    assert_eq!(shipped["shipped"], true);
    assert!(shipped["text"].as_str().unwrap().contains("{worktree}"));

    server
        .ok(
            &key,
            "worker_spawn",
            json!({ "repo": "app", "branch": "fix/a" }),
        )
        .await;
    let worker = server.settled(&key, "app", "fix/a").await;
    let told = given(&server, worker["id"].as_str().unwrap());
    assert!(told.contains("- Repository: app"), "{told}");
    assert!(told.contains("- Branch: fix/a"), "{told}");
    assert!(told.contains(worker["path"].as_str().unwrap()), "{told}");
    assert!(told.contains("- Linear issue: none"), "{told}");
    // The session reads that file into its system prompt.
    let command = &server.mux.sessions()[0].command;
    assert!(command.contains(".briefing.md')\""), "{command}");

    // It goes with the worktree.
    let rm = json!({ "repo": "app", "branch": "fix/a" });
    server.ok(&key, "worktree_rm", rm).await;
    let left = server.state.place.data_dir.join("workers");
    assert_eq!(fs::read_dir(left).unwrap().count(), 0);
}

#[tokio::test]
async fn the_account_s_own_briefing_is_what_the_next_worker_gets() {
    let server = Server::new().await;
    let key = server.key("laptop").await;
    let path = server.git_repo("app");
    server
        .ok(&key, "repo_add", json!({ "name": "app", "path": path }))
        .await;

    let before = server.local("briefing_get", json!({})).await["result"].clone();
    let mine = "You are in {repo} on {branch}. Ask before deleting anything.";
    let saved = server
        .local(
            "briefing_set",
            json!({ "text": mine, "expect_revision": before["revision"] }),
        )
        .await["result"]
        .clone();
    assert_eq!(saved["shipped"], false);
    assert_eq!(saved["text"], mine);

    server
        .ok(
            &key,
            "worker_spawn",
            json!({ "repo": "app", "branch": "a" }),
        )
        .await;
    let worker = server.settled(&key, "app", "a").await;
    assert_eq!(
        given(&server, worker["id"].as_str().unwrap()),
        "You are in app on a. Ask before deleting anything."
    );

    // An edit made against text that is no longer there is refused.
    let stale = server
        .local(
            "briefing_set",
            json!({ "text": "x", "expect_revision": before["revision"] }),
        )
        .await;
    let message = stale["error"]["message"].as_str().unwrap();
    assert!(message.contains("changed since it was read"), "{message}");

    let reset = server.local("briefing_reset", json!({})).await["result"].clone();
    assert_eq!(reset["shipped"], true);
    assert_eq!(reset["text"], before["text"]);
}

#[tokio::test]
async fn a_briefing_nit_cannot_fill_in_is_refused_and_only_the_account_changes_it() {
    let server = Server::new().await;
    let key = server.key("laptop").await;

    let unknown = server
        .local("briefing_set", json!({ "text": "You are on {planet}." }))
        .await;
    let message = unknown["error"]["message"].as_str().unwrap();
    assert!(message.contains("`{planet}`"), "{message}");
    assert!(!server.state.place.briefing_file.exists());

    let refused = server
        .refused(&key, "briefing_set", json!({ "text": "x" }))
        .await;
    assert!(refused.contains("only the account"), "{refused}");
    let refused = server.refused(&key, "briefing_reset", json!({})).await;
    assert!(refused.contains("only the account"), "{refused}");
}
