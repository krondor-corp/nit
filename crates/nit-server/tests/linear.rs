//! Linear through the real router, against a stand-in for Linear's API:
//! giving nit a key, reading issues and the documents they link to, and
//! spawning an agent on an issue.

mod common;

use serde_json::{json, Value};

use common::{linear, linear_issue, Server, LINEAR_KEY};

/// A Linear with one issue that links to one document, and a server
/// connected to it with a repo `app` and a key for a caller.
async fn connected() -> (Server, String) {
    let described = "Edits made offline vanish. See \
                     [the plan](https://linear.app/k/document/sync-plan-1a2b3c4d5e6f).";
    let issues = json!([
        linear_issue("KRO-12", "Sync loses edits", described),
        linear_issue("KRO-13", "Rename dialog flickers", ""),
    ]);
    let documents = json!([{
        "title": "Sync plan",
        "slugId": "1a2b3c4d5e6f",
        "url": "https://linear.app/k/document/sync-plan-1a2b3c4d5e6f",
        "content": "Keep a log of edits and replay it.",
    }]);
    let server = Server::with_linear(&linear(issues, documents).await).await;
    let key = server.key("laptop").await;
    let connected = server
        .local(
            "linear_connect",
            json!({ "name": "krondor", "api_key": LINEAR_KEY }),
        )
        .await;
    assert_eq!(connected["result"]["account"], "Ada <ada@example.com>");
    let path = server.git_repo("app");
    server
        .ok(&key, "repo_add", json!({ "name": "app", "path": path }))
        .await;
    (server, key)
}

#[tokio::test]
async fn a_key_linear_accepts_is_kept_and_never_shown_again() {
    let (server, key) = connected().await;
    let listed = server.ok(&key, "linear_ls", json!({})).await;
    assert_eq!(listed["connections"][0]["name"], "krondor");
    assert!(!listed.to_string().contains(LINEAR_KEY), "{listed}");

    // Only the account gives nit a key, or takes one away.
    let params = json!({ "name": "other", "api_key": LINEAR_KEY });
    let refused = server.refused(&key, "linear_connect", params).await;
    assert!(refused.contains("only the account"), "{refused}");

    server
        .local("linear_disconnect", json!({ "name": "krondor" }))
        .await;
    let none = server
        .refused(&key, "issue_get", json!({ "issue": "KRO-12" }))
        .await;
    assert!(none.contains("nit config linear connect"), "{none}");
}

#[tokio::test]
async fn a_key_linear_refuses_is_not_kept() {
    let server = Server::with_linear(&linear(json!([]), json!([])).await).await;
    let refused = server
        .local(
            "linear_connect",
            json!({ "name": "krondor", "api_key": "lin_api_wrong" }),
        )
        .await;
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(message.contains("Authentication required"), "{message}");
    let listed = server.local("linear_ls", json!({})).await;
    assert_eq!(listed["result"]["connections"], json!([]));
}

#[tokio::test]
async fn an_issue_comes_with_the_documents_it_links_to() {
    let (server, key) = connected().await;
    let issue = server
        .ok(&key, "issue_get", json!({ "issue": "KRO-12" }))
        .await;
    assert_eq!(issue["title"], "Sync loses edits");
    assert_eq!(issue["state_type"], "unstarted");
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
    let same = server.ok(&key, "issue_get", by_branch).await;
    assert_eq!(same["identifier"], "KRO-12");

    // With no issue named, it is the one the branch checked out at a
    // path is for: here a branch a person made by hand.
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    common::git(&repo, &["checkout", "-q", "-b", "al/kro-13-rename-dialog"]);
    let here = server.ok(&key, "issue_get", json!({ "path": repo })).await;
    assert_eq!(here["identifier"], "KRO-13");
    common::git(&repo, &["checkout", "-q", "-b", "tidy-up"]);
    let nowhere = server
        .refused(&key, "issue_get", json!({ "path": repo }))
        .await;
    assert!(
        nowhere.contains("does not name a Linear issue"),
        "{nowhere}"
    );

    let missing = server
        .refused(&key, "issue_get", json!({ "issue": "KRO-99" }))
        .await;
    assert!(missing.contains("no issue `KRO-99`"), "{missing}");

    let listed = server.ok(&key, "issue_ls", json!({ "team": "KRO" })).await;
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
    let (server, key) = connected().await;
    let spawned = server
        .ok(
            &key,
            "worker_spawn",
            json!({ "repo": "app", "issue": "KRO-12", "prompt": "Start with a test." }),
        )
        .await;
    assert_eq!(spawned["branch"], "feature/kro-12-work");
    assert_eq!(spawned["issue"], "KRO-12");

    let worker: Value = server.settled(&key, "app", "feature/kro-12-work").await;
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
    let shown = server.ok(&key, "issue_get", here).await;
    assert_eq!(shown["identifier"], "KRO-12");

    // The issue is worked in one place.
    let elsewhere = json!({ "repo": "app", "issue": "KRO-12", "branch": "another" });
    let refused = server.refused(&key, "worker_spawn", elsewhere).await;
    assert!(
        refused.contains("KRO-12 is already being worked in `app`"),
        "{refused}"
    );

    // Neither a branch nor an issue is nothing to work on.
    let nothing = server
        .refused(&key, "worker_spawn", json!({ "repo": "app" }))
        .await;
    assert!(nothing.contains("give `branch`"), "{nothing}");
}
