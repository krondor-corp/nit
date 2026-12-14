//! Linear through the real router, against a stand-in for Linear's API:
//! giving nit a key, reading issues and the documents they link to, and
//! spawning an agent on an issue.

mod common;

use std::fs;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use common::{linear, linear_issue, Server, LINEAR_KEY};

/// A Linear with one issue that links to one document, and a server
/// connected to it with a repo `app`.
async fn connected() -> Server {
    let described = "Edits made offline vanish. See \
                     [the plan](https://linear.app/k/document/sync-plan-1a2b3c4d5e6f).";
    connected_with(json!([
        linear_issue("KRO-12", "Sync loses edits", described),
        linear_issue("KRO-13", "Rename dialog flickers", ""),
    ]))
    .await
}

/// A Linear with these issues and the one document, and a server
/// connected to it with a repo `app`.
async fn connected_with(issues: Value) -> Server {
    let documents = json!([{
        "title": "Sync plan",
        "slugId": "1a2b3c4d5e6f",
        "url": "https://linear.app/k/document/sync-plan-1a2b3c4d5e6f",
        "content": "Keep a log of edits and replay it.",
    }]);
    let server = Server::with_linear(&linear(issues, documents).await).await;
    let path = server.git_repo("app");
    server.register("app", &path).await;
    server
}

#[tokio::test]
async fn without_a_profile_reading_linear_says_how_to_give_it_one() {
    let server = Server::new().await;
    let none = server
        .refused("issue_get", json!({ "issue": "KRO-12" }))
        .await;
    assert!(none.contains("no Linear profile"), "{none}");
    assert!(none.contains("key_file"), "{none}");
}

#[tokio::test]
async fn a_profile_s_key_is_the_file_it_names_read_at_each_use() {
    let url = linear(json!([linear_issue("KRO-12", "Sync", "")]), json!([])).await;
    let server = Server::with_linear_key(&url, None).await;
    let file = server.dir.path().join("linear-key");
    // The config alone: no harness of it is used here.
    let config = format!(
        "[profiles.linear]\nkey_file = \"{}\"\nteam = \"KRO\"\n",
        file.display()
    );
    fs::write(server.state.paths.config_file(), config).unwrap();

    // Named, but not there yet: said so.
    let missing = server
        .refused("issue_get", json!({ "issue": "KRO-12" }))
        .await;
    assert!(missing.contains("linear-key"), "{missing}");

    // Written after the daemon started: no restart needed.
    fs::write(&file, format!("{LINEAR_KEY}\n")).unwrap();
    let issue = server.ok("issue_get", json!({ "issue": "KRO-12" })).await;
    assert_eq!(issue["identifier"], "KRO-12");

    fs::write(&file, "\n").unwrap();
    let empty = server
        .refused("issue_get", json!({ "issue": "KRO-12" }))
        .await;
    assert!(empty.contains("is empty"), "{empty}");
}

#[tokio::test]
async fn a_key_linear_refuses_is_said_as_linear_says_it() {
    let url = linear(json!([]), json!([])).await;
    let server = Server::with_linear_key(&url, Some("lin_api_wrong")).await;
    let refused = server
        .refused("issue_get", json!({ "issue": "KRO-12" }))
        .await;
    assert!(refused.contains("Authentication required"), "{refused}");
}

#[tokio::test]
async fn an_issue_comes_with_the_documents_it_links_to() {
    let server = connected().await;
    let issue = server.ok("issue_get", json!({ "issue": "KRO-12" })).await;
    assert_eq!(issue["title"], "Sync loses edits");
    assert_eq!(issue["state"], "unstarted");
    assert_eq!(issue["labels"], json!(["bot"]));
    assert_eq!(
        issue["blocked_by"],
        json!([{ "identifier": "KRO-1", "done": true }])
    );
    assert_eq!(issue["documents"][0]["title"], "Sync plan");
    assert_eq!(
        issue["documents"][0]["content"],
        "Keep a log of edits and replay it."
    );

    // A branch name with the id in it finds the same issue.
    let by_branch = json!({ "issue": "feature/kro-12-sync-loses-edits" });
    let same = server.ok("issue_get", by_branch).await;
    assert_eq!(same["identifier"], "KRO-12");

    // With no issue named, it is the one the branch checked out at a
    // path is for: here a branch a person made by hand.
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    common::git(&repo, &["checkout", "-q", "-b", "al/kro-13-rename-dialog"]);
    let here = server.ok("issue_get", json!({ "path": repo })).await;
    assert_eq!(here["identifier"], "KRO-13");
    common::git(&repo, &["checkout", "-q", "-b", "tidy-up"]);
    let nowhere = server.refused("issue_get", json!({ "path": repo })).await;
    assert!(
        nowhere.contains("does not name a Linear issue"),
        "{nowhere}"
    );

    let missing = server
        .refused("issue_get", json!({ "issue": "KRO-99" }))
        .await;
    assert!(missing.contains("no issue `KRO-99`"), "{missing}");

    let listed = server.ok("issue_ls", json!({ "team": "KRO" })).await;
    let ids: Vec<&str> = listed["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["identifier"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["KRO-12", "KRO-13"]);
}

#[tokio::test]
async fn a_spawn_on_an_issue_takes_its_branch_and_tells_the_agent_what_it_says() {
    let server = connected().await;
    let spawned = server
        .ok(
            "worker_spawn",
            json!({ "repo": "app", "issue": "KRO-12", "prompt": "Start with a test." }),
        )
        .await;
    assert_eq!(spawned["branch"], "feature/kro-12-work");
    assert_eq!(spawned["issue"], "KRO-12");

    let worker: Value = server.settled("app", "feature/kro-12-work").await;
    assert_eq!(worker["state"], "running", "{worker}");
    let told = &server.mux.sessions()[0].command;
    for part in [
        "Linear issue KRO-12: Sync loses edits",
        "Edits made offline vanish.",
        "Keep a log of edits and replay it.",
        "Start with a test.",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }

    // From inside its worktree, the issue needs no naming.
    let here = json!({ "path": worker["path"] });
    let shown = server.ok("issue_get", here).await;
    assert_eq!(shown["identifier"], "KRO-12");

    // The issue is worked in one place.
    let elsewhere = json!({ "repo": "app", "issue": "KRO-12", "branch": "another" });
    let refused = server.refused("worker_spawn", elsewhere).await;
    assert!(
        refused.contains("KRO-12 is already being worked in `app`"),
        "{refused}"
    );

    // Neither a branch nor an issue is nothing to work on.
    let nothing = server
        .refused("worker_spawn", json!({ "repo": "app" }))
        .await;
    assert!(nothing.contains("give `branch`"), "{nothing}");
}

/// Where `id` is in Linear, once it is in `state`: moving an issue is a job,
/// and runs after the spawn that queued it.
async fn once_in(server: &Server, id: &str, state: &str) -> Value {
    for _ in 0..200 {
        let issue = server.ok("issue_get", json!({ "issue": id })).await;
        if issue["state"] == state {
            return issue;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("{id} never became {state}");
}

#[tokio::test]
async fn a_spawn_on_an_issue_not_started_yet_moves_it_to_started_and_one_in_review_stays() {
    let mut backlog = linear_issue("KRO-12", "Sync loses edits", "");
    backlog["state"] = json!({ "id": "state-backlog", "name": "Backlog", "type": "backlog" });
    let mut review = linear_issue("KRO-13", "Rename dialog flickers", "");
    review["state"] = json!({ "id": "state-in-review", "name": "In Review", "type": "started" });
    let server = connected_with(json!([backlog, review])).await;

    for issue in ["KRO-13", "KRO-12"] {
        server
            .ok("worker_spawn", json!({ "repo": "app", "issue": issue }))
            .await;
    }
    let moved = once_in(&server, "KRO-12", "started").await;
    assert_eq!(moved["state"], "started");
    // Moved in the order spawned: KRO-13's turn has passed, and it is
    // where it was.
    let kept = server.ok("issue_get", json!({ "issue": "KRO-13" })).await;
    assert_eq!(kept["state"], "started");
}

#[tokio::test]
async fn one_call_cancels_an_issue_and_changes_nothing_else() {
    let server = connected().await;
    let canceled = server
        .ok(
            "issue_set",
            json!({ "issue": "KRO-13", "state": "canceled" }),
        )
        .await;
    assert_eq!(canceled["state"], "canceled", "{canceled}");
    assert_eq!(canceled["title"], "Rename dialog flickers");
    assert_eq!(canceled["labels"], json!(["bot"]));
    assert_eq!(canceled["priority"], 2);
    let read = server.ok("issue_get", json!({ "issue": "KRO-13" })).await;
    assert_eq!(read["state"], "canceled");
}

#[tokio::test]
async fn one_call_assigns_an_issue_to_me_and_adds_a_label_leaving_its_others() {
    let server = connected().await;
    let changed = server
        .ok(
            "issue_set",
            json!({ "issue": "KRO-13", "assignee": "me", "add_labels": ["DOCS"],
                    "priority": "urgent", "title": "Rename dialog flickers on open" }),
        )
        .await;
    assert_eq!(changed["assignee"], "Ada", "{changed}");
    assert_eq!(changed["labels"], json!(["bot", "docs"]));
    assert_eq!(changed["priority"], 1, "urgent");
    assert_eq!(changed["title"], "Rename dialog flickers on open");
    assert_eq!(changed["state"], "unstarted");

    // Taken off again, and unassigned.
    let changed = server
        .ok(
            "issue_set",
            json!({ "issue": "KRO-13", "assignee": "none", "remove_labels": ["bot"] }),
        )
        .await;
    assert!(changed["assignee"].is_null(), "{changed}");
    assert_eq!(changed["labels"], json!(["docs"]));
}

#[tokio::test]
async fn a_wrong_assignee_label_or_state_is_refused_naming_it_and_the_issue_is_unchanged() {
    let server = connected().await;
    let before = server.ok("issue_get", json!({ "issue": "KRO-13" })).await;
    for (wrong, names) in [
        (
            json!({ "assignee": "nobody@example.com", "state": "canceled" }),
            "`nobody@example.com`",
        ),
        (
            json!({ "assignee": "sam", "add_labels": ["docs"] }),
            "`sam` is more than one",
        ),
        (
            json!({ "add_labels": ["docs", "nonesuch"], "state": "canceled" }),
            "`nonesuch`",
        ),
        (
            json!({ "remove_labels": ["gone"], "title": "New" }),
            "`gone`",
        ),
        (
            json!({ "state": "triage", "add_labels": ["docs"] }),
            "`triage`",
        ),
        (json!({ "state": "closed" }), "`closed`"),
        (
            json!({ "blocked_by": ["KRO-12", "KRO-99"], "state": "canceled" }),
            "no issue `KRO-99`",
        ),
        (json!({ "blocked_by": ["nope"] }), "`nope`"),
        (
            json!({ "blocked_by": ["kro-13"] }),
            "KRO-13 can't block itself",
        ),
        (
            json!({ "unblocked_by": ["KRO-12"], "title": "New" }),
            "KRO-12 doesn't block KRO-13",
        ),
        (
            json!({ "blocked_by": ["KRO-12"], "unblocked_by": ["KRO-12"] }),
            "both added and taken off",
        ),
        (json!({}), "nothing to change"),
    ] {
        let mut call = wrong.clone();
        call["issue"] = json!("KRO-13");
        let refused = server.call("issue_set", call).await;
        assert!(refused.to_string().contains(names), "{wrong}: {refused}");
    }
    let after = server.ok("issue_get", json!({ "issue": "KRO-13" })).await;
    assert_eq!(after, before);

    let missing = server
        .call(
            "issue_set",
            json!({ "issue": "KRO-99", "state": "canceled" }),
        )
        .await;
    assert!(
        missing.to_string().contains("no issue `KRO-99`"),
        "{missing}"
    );
}

#[tokio::test]
async fn an_issue_set_blocked_lists_its_blocker_and_keeps_its_others_until_one_is_taken_off() {
    let server = connected().await;
    let blocked = server
        .ok(
            "issue_set",
            json!({ "issue": "KRO-13", "blocked_by": ["KRO-12"] }),
        )
        .await;
    let both = json!([
        { "identifier": "KRO-1", "done": true },
        { "identifier": "KRO-12", "done": false },
    ]);
    assert_eq!(blocked["blocked_by"], both, "{blocked}");
    assert_eq!(blocked["labels"], json!(["bot"]));
    let read = server.ok("issue_get", json!({ "issue": "KRO-13" })).await;
    assert_eq!(read["blocked_by"], both);

    // Said again, it is still blocked once.
    let again = server
        .ok(
            "issue_set",
            json!({ "issue": "KRO-13", "blocked_by": ["KRO-12"] }),
        )
        .await;
    assert_eq!(again["blocked_by"], both, "{again}");

    // Taken off: the other stays, and KRO-12 is as it was.
    let unblocked = server
        .ok(
            "issue_set",
            json!({ "issue": "KRO-13", "unblocked_by": ["KRO-12"] }),
        )
        .await;
    assert_eq!(
        unblocked["blocked_by"],
        json!([{ "identifier": "KRO-1", "done": true }]),
        "{unblocked}"
    );
    let other = server.ok("issue_get", json!({ "issue": "KRO-12" })).await;
    assert_eq!(
        other["blocked_by"],
        json!([{ "identifier": "KRO-1", "done": true }])
    );
}
