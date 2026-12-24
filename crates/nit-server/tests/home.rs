//! Workers on tasks in a profile's home, through the real router and
//! against a stand-in Linear: work that belongs to no repo, picked up or
//! started by hand, any number at once beside the standing worker.

mod common;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use common::{git, linear, linear_issue, Server, LINEAR_KEY};
use nit_server::pickup::Survey;

/// The project whose issues are worked in `ada`'s home, and her rule.
const JOBS: &str = "[[profiles.ada.rules]]\nname = \"bot\"\nagent = \"sonnet\"\n\
    labels = [\"bot\"]\n\
    [profiles.ada.spawn]\njobs = { linear_project = \"app\", home = true }\n";

/// A server on a Linear holding KRO-1 to KRO-3, with the profile `ada`,
/// who has a home and runs `opus`, and `work`, whose team has the same
/// key and whose Linear can't be reached. `more` is added to the config.
/// The server, and the home.
async fn housed(more: &str) -> (Server, PathBuf) {
    let issues = ["KRO-1", "KRO-2", "KRO-3"].map(|id| {
        let mut issue = linear_issue(id, &format!("Do {id}"), "");
        issue["inverseRelations"] = json!({ "nodes": [] });
        issue
    });
    let url = linear(json!(issues), json!([])).await;
    let server = Server::with_linear_key(&url, Some(LINEAR_KEY)).await;
    let root = server.dir.path().canonicalize().unwrap();
    let home = root.join("ada-home");
    fs::write(root.join("ada.md"), "Keep the inbox tidy.\n").unwrap();
    server.agents(&format!(
        "max_workers = 2\ndefault = \"haiku\"\n\
         [harnesses.h]\nprovider = \"claude-code\"\nbin = \"{bin}\"\nconfig_dir = \"{settings}\"\n\
         [agents.haiku]\nharness = \"h\"\nmodel = \"haiku\"\n\
         [agents.opus]\nharness = \"h\"\nmodel = \"opus\"\n\
         [agents.sonnet]\nharness = \"h\"\nmodel = \"sonnet\"\n\
         [profiles.ada]\nkey_file = \"{root}/linear-key\"\nteam = \"KRO\"\nagent = \"opus\"\n\
         home = \"{home}\"\ndirs = [\"{root}\"]\nprompt_file = \"{root}/ada.md\"\n\
         [profiles.work]\nkey_file = \"{root}/no-key\"\nteam = \"KRO\"\n{more}",
        bin = server.harness("agent", "9.9.9"),
        settings = server.claude_dir(),
        root = root.display(),
        home = home.display(),
    ));
    let config = server.state.config().await.unwrap();
    server
        .state
        .declared
        .reconcile(&config, &server.state.db)
        .await;
    (server, home)
}

/// Start a worker in the home: it, once it is running.
async fn spawn(server: &Server, name: &str, params: Value) -> Value {
    server.ok("worker_spawn", params).await;
    let worker = server.settled("ada", name).await;
    assert_eq!(worker["state"], "running", "{worker}");
    worker
}

fn id(worker: &Value) -> &str {
    worker["id"].as_str().unwrap()
}

#[tokio::test]
async fn an_issue_a_rule_takes_gets_a_worker_in_the_home_and_linear_shows_it_started() {
    let (server, home) = housed(JOBS).await;
    let listed = server.ok("pickup_ls", json!({})).await;
    let jobs = &listed["projects"][0];
    assert_eq!(jobs["project"], "jobs", "{listed}");
    assert!(jobs["away"].is_null(), "{listed}");
    assert_eq!(jobs["issues"][0]["decision"], "take", "{listed}");

    // It counts against the cap, which is two.
    let acted = Survey::pick_up(&server.state).await.unwrap();
    assert!(acted.failed.is_empty(), "{acted:?}");
    let started: Vec<&str> = acted.started.iter().map(|s| s.branch.as_str()).collect();
    assert_eq!(started, ["kro-1", "kro-2"]);
    assert_eq!(acted.waiting.len(), 1, "{acted:?}");

    let worker = server.settled("ada", "kro-1").await;
    assert_eq!(worker["state"], "running", "{worker}");
    assert_eq!(worker["issue"], "KRO-1", "{worker}");
    assert_eq!(worker["agent"], "sonnet", "the rule's: {worker}");
    assert_eq!(worker["home_of"], "ada", "{worker}");
    assert_eq!(worker["path"], home.to_string_lossy().as_ref(), "{worker}");
    // Nothing was made or put in the home for it.
    assert_eq!(fs::read_dir(&home).unwrap().count(), 0);

    let sessions = server.mux.sessions();
    let session = sessions.iter().find(|s| s.label == "kro-1").unwrap();
    assert_eq!(session.cwd, home);
    assert!(session.command.contains("--add-dir '"), "{session:?}");
    assert!(
        session.command.contains("issue KRO-1: Do KRO-1"),
        "{session:?}"
    );
    assert!(
        session.command.contains("this task is thread"),
        "{session:?}"
    );
    assert!(!session.command.contains("pull request"), "{session:?}");
    let prompt = server
        .state
        .paths
        .workers_dir()
        .join(format!("{}.prompt.md", id(&worker)));
    let prompt = fs::read_to_string(prompt).unwrap();
    assert!(prompt.contains("- Linear issue: KRO-1"), "{prompt}");
    assert!(prompt.contains("You may not be alone."), "{prompt}");
    assert!(prompt.contains("Keep the inbox tidy."), "{prompt}");

    for _ in 0..200 {
        let named = json!({ "issue": "KRO-1", "profile": "ada" });
        if server.ok("issue_get", named).await["state"] == "started" {
            return;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("KRO-1 was never moved to started");
}

#[tokio::test]
async fn workers_in_one_home_run_at_once_beside_the_standing_one_each_with_its_own_threads() {
    // With no project worked there: the profile alone says whose Linear
    // an issue is in, though another has a team of the same key.
    let (server, _home) = housed("").await;
    let on_issue = spawn(&server, "kro-1", json!({ "repo": "ada", "issue": "KRO-1" })).await;
    assert_eq!(on_issue["agent"], "opus", "the profile's: {on_issue}");
    let named =
        json!({ "repo": "ada", "branch": "letters", "prompt": "Write.", "agent": "sonnet" });
    let named = spawn(&server, "letters", named).await;
    assert_eq!(named["agent"], "sonnet", "the spawn's: {named}");
    let hello = json!({ "repo": "ada", "branch": "home", "body": "hello" });
    server.ok("thread_comment", hello).await;
    for _ in 0..400 {
        if server.mux.sessions().len() == 3 {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    let standing = server.settled("ada", "home").await;
    assert_eq!(standing["state"], "running", "{standing}");

    for (worker, name) in [
        (&on_issue, "kro-1"),
        (&named, "letters"),
        (&standing, "home"),
    ] {
        let threads = json!({ "repo": "ada", "branch": name });
        let threads = server.ok("thread_ls", threads).await;
        let threads = threads["threads"].as_array().unwrap();
        assert_eq!(threads.len(), 1, "{name}: {threads:?}");
        assert_eq!(threads[0]["worktree"], worker["id"], "{name}");
        // And its agent sees no other's.
        let seen = server.as_agent(id(worker), "thread_ls", json!({})).await;
        let seen = seen.unwrap()["threads"].as_array().unwrap().len();
        assert_eq!(seen, 1, "{name}");
    }
    // Only the standing worker has schedules.
    let refused = server
        .as_agent(id(&on_issue), "schedule_ls", json!({}))
        .await
        .unwrap_err();
    assert!(refused.contains("only a profile's standing"), "{refused}");
}

#[tokio::test]
async fn a_worker_in_a_home_whose_session_ended_is_resumed_by_a_spawn_of_its_name() {
    let (server, home) = housed("").await;
    let params = json!({ "repo": "ada", "branch": "letters", "prompt": "Write." });
    let first = spawn(&server, "letters", params.clone()).await;
    let busy = server.refused("worker_spawn", params.clone()).await;
    assert!(busy.contains("already has a worker"), "{busy}");
    let report = json!({ "worker": id(&first), "activity": "working" });
    server.ok("worker_report", report).await;
    server.mux.end(&server.mux.sessions()[0].id);
    server.settled("ada", "letters").await;
    let again = spawn(&server, "letters", params).await;
    assert_eq!(again["id"], first["id"]);
    let session = &server.mux.sessions()[1];
    assert!(session.command.contains("--resume"), "{session:?}");
    assert_eq!(session.cwd, home);
}

#[tokio::test]
async fn the_standing_worker_s_name_is_nobody_else_s_and_a_worker_in_a_home_has_no_pr() {
    let (server, _home) = housed("").await;
    for params in [
        json!({ "repo": "ada", "branch": "home", "prompt": "go" }),
        json!({ "repo": "ada", "branch": "home", "issue": "KRO-1" }),
    ] {
        let refused = server.refused("worker_spawn", params).await;
        assert!(
            refused.contains("the standing worker of `ada`"),
            "{refused}"
        );
    }
    assert!(server.mux.sessions().is_empty());
    spawn(&server, "a", json!({ "repo": "ada", "branch": "a" })).await;
    let look = json!({ "repo": "ada", "branch": "a" });
    let look = server.refused("worker_look", look).await;
    assert!(look.contains("it has no PR"), "{look}");
}

#[tokio::test]
async fn a_path_in_a_home_is_the_calling_worker_s_issue_and_never_a_guess() {
    let (server, home) = housed("").await;
    let one = spawn(&server, "kro-1", json!({ "repo": "ada", "issue": "KRO-1" })).await;
    let two = spawn(&server, "kro-2", json!({ "repo": "ada", "issue": "KRO-2" })).await;
    let plain = spawn(&server, "a", json!({ "repo": "ada", "branch": "a" })).await;
    let here = json!({ "path": home });
    let refused = server.refused("issue_get", here.clone()).await;
    assert!(
        refused.contains("the home of the profile `ada`"),
        "{refused}"
    );
    for (worker, issue) in [(&one, "KRO-1"), (&two, "KRO-2")] {
        let own = server.as_agent(id(worker), "issue_get", here.clone()).await;
        assert_eq!(own.unwrap()["identifier"], issue);
    }
    let none = server.as_agent(id(&plain), "issue_get", here.clone()).await;
    assert!(none.unwrap_err().contains("say which"));

    // The same where the home is itself a checkout; one inside it is
    // whatever its own branch is for.
    git(&home, &["init", "--quiet", "--initial-branch=kro-3"]);
    git(
        &home,
        &["commit", "--quiet", "--allow-empty", "-m", "first"],
    );
    let refused = server.refused("issue_get", here).await;
    assert!(
        refused.contains("the home of the profile `ada`"),
        "{refused}"
    );
    let inner = home.join("inner");
    fs::create_dir(&inner).unwrap();
    git(&inner, &["init", "--quiet", "--initial-branch=kro-3"]);
    git(
        &inner,
        &["commit", "--quiet", "--allow-empty", "-m", "first"],
    );
    let inner = json!({ "path": inner, "profile": "ada" });
    let inner = server.ok("issue_get", inner).await;
    assert_eq!(inner["identifier"], "KRO-3");
}

#[tokio::test]
async fn a_worker_in_a_home_files_in_the_project_worked_there_and_keeps_to_its_profile() {
    let elsewhere = format!("{JOBS}[projects.other]\nprofile = \"work\"\n");
    let (server, _home) = housed(&elsewhere).await;
    let worker = spawn(&server, "a", json!({ "repo": "ada", "branch": "a" })).await;
    let file = |params: Value| server.as_agent(id(&worker), "issue_new", params);
    let filed = file(json!({ "title": "Found on the way" })).await.unwrap();
    assert!(filed["identifier"].as_str().unwrap().starts_with("KRO-"));
    let refused = file(json!({ "title": "Not mine", "project": "other" }))
        .await
        .unwrap_err();
    assert!(refused.contains("it keeps to its own"), "{refused}");

    // The standing worker speaks for its person: it names the project.
    let standing = server.settled("ada", "home").await;
    let refused = server
        .as_agent(id(&standing), "issue_new", json!({ "title": "Which?" }))
        .await
        .unwrap_err();
    assert!(refused.contains("give `project`"), "{refused}");
}
