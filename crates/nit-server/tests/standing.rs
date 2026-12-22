//! A profile's standing worker, through the real router: its home known
//! beside the repos, its one long-lived session started when something
//! is said to it and resumed from then on, and its directory never
//! nit's to remove or ask git about.

mod common;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use common::Server;

/// A server whose config has a profile `ada` with a home, another
/// directory and standing instructions: the server, and the home.
async fn housed() -> (Server, PathBuf) {
    let server = Server::new().await;
    let root = server.dir.path().canonicalize().unwrap();
    let (home, other) = (root.join("ada-home"), root.join("drop box"));
    fs::create_dir_all(&other).unwrap();
    let instructions = root.join("ada.md");
    fs::write(&instructions, "Keep the inbox tidy.\n").unwrap();
    let text = format!(
        "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{}\"\nconfig_dir = \"{}\"\n\
         [profiles.ada]\nkey_file = \"{}\"\nteam = \"KRO\"\n\
         home = \"{}\"\ndirs = [\"{}\"]\nprompt_file = \"{}\"\n",
        root.join("agent").display(),
        server.claude_dir(),
        root.join("no-key").display(),
        home.display(),
        other.display(),
        instructions.display(),
    );
    server.agents(&text);
    let config = server.state.config().await.unwrap();
    server
        .state
        .declared
        .reconcile(&config, &server.state.db)
        .await;
    (server, home)
}

async fn standing(server: &Server) -> Value {
    server.settled("ada", "home").await
}

/// The standing worker, once what was said has reached it: delivery is
/// a job, so its session is up a moment after the thread is made.
async fn running(server: &Server, sessions: usize) -> Value {
    for _ in 0..400 {
        let worker = standing(server).await;
        if worker["state"] == "running" && server.mux.sessions().len() == sessions {
            return worker;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("the standing worker never ran: {}", standing(server).await);
}

/// Say `body` to the profile's standing worker: the thread.
async fn say(server: &Server, body: &str) -> Value {
    server
        .ok(
            "thread_comment",
            json!({ "repo": "ada", "branch": "home", "body": body }),
        )
        .await
}

#[tokio::test]
async fn a_profile_s_home_is_known_beside_the_repos_with_its_standing_worker_ready() {
    let (server, home) = housed().await;
    // Nothing was there: the directory is made, and nothing put in it.
    assert!(home.is_dir());
    assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    let listed = server.ok("repo_ls", json!({})).await;
    let place = &listed["repos"][0];
    assert_eq!(place["name"], "ada", "{listed}");
    assert_eq!(place["home_of"], "ada", "{listed}");
    assert_eq!(place["path"], home.to_string_lossy().as_ref(), "{listed}");
    // Its worker is there before anything is said, with no session yet.
    let worker = standing(&server).await;
    assert_eq!(worker["state"], "ready", "{worker}");
    assert_eq!(worker["path"], home.to_string_lossy().as_ref(), "{worker}");
    assert!(server.mux.sessions().is_empty());
    // Reconciling again changes nothing: it is the same worker.
    let config = server.state.config().await.unwrap();
    server
        .state
        .declared
        .reconcile(&config, &server.state.db)
        .await;
    assert_eq!(standing(&server).await["id"], worker["id"]);
}

#[tokio::test]
async fn saying_something_to_a_profile_starts_its_standing_worker_in_its_home() {
    let (server, home) = housed().await;
    let thread = say(&server, "what is in the inbox?").await;
    let worker = running(&server, 1).await;
    let sessions = server.mux.sessions();
    let [session] = sessions.as_slice() else {
        panic!("one session: {sessions:?}");
    };
    assert_eq!(session.cwd, home);
    assert_eq!(session.group, "nit-ada");
    assert_eq!(session.label, "home");
    // A new session, given the profile's other directory, and told the
    // thread to read.
    assert!(session.command.contains("--session-id"), "{session:?}");
    assert!(
        session.command.contains("--add-dir '"),
        "{}",
        session.command
    );
    assert!(session.command.contains("drop box'"), "{}", session.command);
    assert!(
        session.command.contains(thread["id"].as_str().unwrap()),
        "{}",
        session.command
    );
    // It is told who it is and what its profile wants of it, not that it
    // is in a worktree.
    let prompt = server
        .state
        .paths
        .workers_dir()
        .join(format!("{}.prompt.md", worker["id"].as_str().unwrap()));
    let prompt = fs::read_to_string(prompt).unwrap();
    assert!(
        prompt.contains("standing worker of the profile `ada`"),
        "{prompt}"
    );
    assert!(prompt.contains("Keep the inbox tidy."), "{prompt}");
    assert!(!prompt.contains("Branch:"), "{prompt}");
    // No snapshot is taken of a home: there is no git there to take it.
    assert!(thread["snapshot"].is_null(), "{thread}");
}

#[tokio::test]
async fn a_standing_worker_whose_session_ended_is_resumed_not_started_anew() {
    let (server, _home) = housed().await;
    say(&server, "first").await;
    let worker = running(&server, 1).await;
    let id = worker["id"].as_str().unwrap();
    // Its hooks reported from the session, so its harness has it.
    server
        .ok(
            "worker_report",
            json!({ "worker": id, "activity": "working" }),
        )
        .await;
    let first = server.mux.sessions()[0].clone();
    server.mux.end(&first.id);
    say(&server, "second").await;
    let again = running(&server, 2).await;
    assert_eq!(again["id"], worker["id"]);
    let sessions = server.mux.sessions();
    assert_eq!(sessions.len(), 2, "{sessions:?}");
    assert!(
        sessions[1].command.contains("--resume"),
        "{}",
        sessions[1].command
    );
    assert_eq!(sessions[1].cwd, first.cwd);
}

#[tokio::test]
async fn removing_a_standing_worker_ends_its_session_and_leaves_its_home_as_it_was() {
    let (server, home) = housed().await;
    fs::write(home.join("notes.md"), "mine\n").unwrap();
    say(&server, "hello").await;
    running(&server, 1).await;
    server
        .ok(
            "worktree_rm",
            json!({ "repo": "ada", "branch": "home", "force": true }),
        )
        .await;
    assert_eq!(fs::read_to_string(home.join("notes.md")).unwrap(), "mine\n");
    let listed = server.ok("worktree_ls", json!({ "repo": "ada" })).await;
    assert_eq!(listed["worktrees"], json!([]), "{listed}");
}

#[tokio::test]
async fn nothing_of_git_s_is_asked_of_a_home() {
    let (server, _home) = housed().await;
    let spawn = server
        .refused("worker_spawn", json!({ "repo": "ada", "branch": "a" }))
        .await;
    assert!(spawn.contains("a profile's home"), "{spawn}");
    let made = server
        .refused("worktree_create", json!({ "repo": "ada", "branch": "a" }))
        .await;
    assert!(made.contains("a profile's home"), "{made}");
    let diff = server
        .refused("worktree_diff", json!({ "repo": "ada", "branch": "home" }))
        .await;
    assert!(diff.contains("not a checkout"), "{diff}");
}
