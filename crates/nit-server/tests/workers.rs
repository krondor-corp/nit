//! Repos and workers through the real router: registering a checkout,
//! spawning work in it, seeing how it is doing, and taking it down.
//! Sessions go to a multiplexer that only remembers; one test, at the
//! end, uses a real tmux of its own.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{self, Command};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use common::Server;
use nit_server::mux::{Multiplexer, Tmux};

/// A server with a key in `ada` and a repo `app` registered.
async fn with_repo() -> (Server, String) {
    let server = Server::new().await;
    let key = server.key("ada", "laptop").await;
    let path = server.git_repo("app");
    server
        .ok(&key, "repo_add", json!({ "name": "app", "path": path }))
        .await;
    (server, key)
}

fn spawn(branch: &str) -> Value {
    json!({ "repo": "app", "branch": branch, "command": "agent" })
}

#[tokio::test]
async fn a_repo_is_registered_by_name_at_its_checkout_s_root() {
    let server = Server::new().await;
    let key = server.key("ada", "laptop").await;
    let path = server.git_repo("app");
    fs::create_dir_all(Path::new(&path).join("src")).unwrap();

    // From anywhere inside it.
    let added = server
        .ok(
            &key,
            "repo_add",
            json!({ "name": "app", "path": format!("{path}/src") }),
        )
        .await;
    assert_eq!(added["path"], path);

    let listed = server.ok(&key, "repo_ls", json!({})).await;
    assert_eq!(listed["repos"][0]["name"], "app");

    // Another workspace on the same server doesn't see it.
    let other = server.key("grace", "laptop").await;
    let theirs = server.ok(&other, "repo_ls", json!({})).await;
    assert_eq!(theirs["repos"], json!([]));
}

#[tokio::test]
async fn a_repo_that_is_not_one_is_refused_with_the_reason() {
    let server = Server::new().await;
    let key = server.key("ada", "laptop").await;
    let path = server.git_repo("app");

    let relative = server
        .refused(&key, "repo_add", json!({ "name": "app", "path": "app" }))
        .await;
    assert!(relative.contains("not absolute"), "{relative}");

    let missing = server
        .refused(
            &key,
            "repo_add",
            json!({ "name": "app", "path": "/no/such/checkout" }),
        )
        .await;
    assert!(
        missing.contains("/no/such/checkout is not a directory"),
        "{missing}"
    );

    let plain = server.dir.path().canonicalize().unwrap();
    let not_git = server
        .refused(&key, "repo_add", json!({ "name": "app", "path": plain }))
        .await;
    assert!(not_git.contains("not inside a git repository"), "{not_git}");

    let bad_name = server
        .refused(&key, "repo_add", json!({ "name": "My App", "path": path }))
        .await;
    assert!(bad_name.contains("not a repo name"), "{bad_name}");

    server
        .ok(&key, "repo_add", json!({ "name": "app", "path": path }))
        .await;
    let twice = server
        .refused(&key, "repo_add", json!({ "name": "app", "path": path }))
        .await;
    assert!(twice.contains("already a repo"), "{twice}");
}

#[tokio::test]
async fn a_spawn_makes_a_worktree_and_starts_the_agent_in_it_with_the_prompt() {
    let (server, key) = with_repo().await;
    let mut params = spawn("fix/login");
    params["prompt"] = json!("fix Ada's login bug");
    let spawned = server.ok(&key, "worker_spawn", params).await;
    assert_eq!(spawned["state"], "starting");

    let worker = server.settled(&key, "app", "fix/login").await;
    assert_eq!(worker["state"], "running", "{worker}");
    assert!(worker.get("phase").is_none());
    let path = worker["path"].as_str().unwrap();
    assert!(path.ends_with("/app/.nit/fix/login"), "{path}");
    assert!(Path::new(path).join("README.md").is_file());

    let sessions = server.mux.sessions();
    assert_eq!(sessions.len(), 1);
    let session = &sessions[0];
    assert_eq!(session.group, "nit-app");
    assert_eq!(session.label, "fix/login");
    assert_eq!(session.cwd, Path::new(path));
    assert_eq!(worker["session"], session.id.as_str());
    assert!(
        session
            .command
            .ends_with(r"&& agent 'fix Ada'\''s login bug'"),
        "{}",
        session.command
    );
}

#[tokio::test]
async fn a_worker_s_session_can_call_back_as_that_worker_and_its_key_never_shows() {
    let (server, key) = with_repo().await;
    server.ok(&key, "worker_spawn", spawn("a")).await;
    let worker = server.settled(&key, "app", "a").await;
    let id = worker["id"].as_str().unwrap();

    // The environment is a file only this account can read, not part of
    // the command.
    let command = &server.mux.sessions()[0].command;
    assert!(!command.contains("nit_"), "{command}");
    let env = server
        .state
        .data_dir
        .join("workers")
        .join(format!("{id}.env"));
    let text = fs::read_to_string(&env).unwrap();
    assert!(text.contains(&format!("NIT_WORKER='{id}'")), "{text}");
    assert!(
        text.contains("NIT_SERVER='http://127.0.0.1:7410'"),
        "{text}"
    );
    assert_eq!(
        fs::metadata(&env).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let token = text
        .lines()
        .find_map(|l| l.strip_prefix("export NIT_API_KEY='"))
        .unwrap()
        .trim_end_matches('\'');

    // What `nit hook waiting` does.
    let me = server.ok(token, "whoami", json!({})).await;
    assert_eq!(me["api_key"], "worker:app/a");
    server
        .ok(
            token,
            "worker_report",
            json!({ "worker": id, "activity": "waiting" }),
        )
        .await;
    let now = server.settled(&key, "app", "a").await;
    assert_eq!(now["activity"], "waiting");
}

#[tokio::test]
async fn a_branch_has_one_worker_however_many_times_it_is_spawned() {
    let (server, key) = with_repo().await;
    let (first, second) = tokio::join!(
        server.rpc("/rpc", &key, "worker_spawn", spawn("a")),
        server.rpc("/rpc", &key, "worker_spawn", spawn("a")),
    );
    let failures: Vec<Value> = [first.json(), second.json()]
        .into_iter()
        .filter(|r| !r["error"].is_null())
        .collect();
    assert_eq!(failures.len(), 1, "{failures:?}");
    let message = failures[0]["error"]["message"].as_str().unwrap();
    assert!(message.contains("already has a worker on `a`"), "{message}");

    server.settled(&key, "app", "a").await;
    assert_eq!(server.mux.sessions().len(), 1);
}

#[tokio::test]
async fn a_failed_on_create_is_recorded_with_its_output_and_the_worktree_is_kept() {
    let (server, key) = with_repo().await;
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    fs::write(
        repo.join("nit.toml"),
        "[worktree]\non_create = \"echo no such registry >&2; exit 3\"\n",
    )
    .unwrap();

    server.ok(&key, "worker_spawn", spawn("a")).await;
    let worker = server.settled(&key, "app", "a").await;
    assert_eq!(worker["state"], "failed");
    assert_eq!(worker["phase"], "worktree");
    let error = worker["error"].as_str().unwrap();
    assert!(error.contains("no such registry"), "{error}");
    assert!(Path::new(worker["path"].as_str().unwrap()).is_dir());
    assert!(server.mux.sessions().is_empty());

    // It is in the way until removed, then the branch can be tried again.
    let again = server.refused(&key, "worker_spawn", spawn("a")).await;
    assert!(again.contains("already has a worker"), "{again}");
    server
        .ok(&key, "worker_rm", json!({ "repo": "app", "branch": "a" }))
        .await;
    assert!(!repo.join(".nit").join("a").exists());
}

#[tokio::test]
async fn a_session_that_will_not_start_fails_the_worker_and_leaves_no_live_key() {
    let (server, key) = with_repo().await;
    server.mux.refuse("no server running");
    server.ok(&key, "worker_spawn", spawn("a")).await;
    let worker = server.settled(&key, "app", "a").await;
    assert_eq!(worker["state"], "failed");
    assert_eq!(worker["phase"], "session");
    assert!(worker["error"]
        .as_str()
        .unwrap()
        .contains("no server running"));

    let live: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM api_keys WHERE name LIKE 'worker:%' AND revoked_at IS NULL",
    )
    .fetch_one(&*server.state.db)
    .await
    .unwrap();
    assert_eq!(live, 0);
}

#[tokio::test]
async fn a_worker_whose_session_ended_is_seen_as_exited_when_it_is_next_read() {
    let (server, key) = with_repo().await;
    server.ok(&key, "worker_spawn", spawn("a")).await;
    let worker = server.settled(&key, "app", "a").await;
    server.mux.end(worker["session"].as_str().unwrap());

    let after = server.settled(&key, "app", "a").await;
    assert_eq!(after["state"], "exited");
    let typed = server
        .refused(
            &key,
            "worker_send",
            json!({ "repo": "app", "branch": "a", "text": "hello" }),
        )
        .await;
    assert!(typed.contains("it is exited"), "{typed}");
}

#[tokio::test]
async fn text_sent_to_a_worker_is_typed_into_its_session() {
    let (server, key) = with_repo().await;
    server.ok(&key, "worker_spawn", spawn("a")).await;
    server.settled(&key, "app", "a").await;
    server
        .ok(
            &key,
            "worker_send",
            json!({ "repo": "app", "branch": "a", "text": "also run the tests" }),
        )
        .await;
    assert_eq!(server.mux.sessions()[0].sent, ["also run the tests"]);
}

#[tokio::test]
async fn a_worker_can_stack_on_another_s_branch_and_report_to_it() {
    let (server, key) = with_repo().await;
    server.ok(&key, "worker_spawn", spawn("layer-1")).await;
    let below = server.settled(&key, "app", "layer-1").await;
    // Something only layer 1 has.
    let below_path = Path::new(below["path"].as_str().unwrap());
    fs::write(below_path.join("one.txt"), "1\n").unwrap();
    common::git(below_path, &["add", "."]);
    common::git(below_path, &["commit", "--quiet", "-m", "layer 1"]);

    let mut params = spawn("layer-2");
    params["base"] = json!("layer-1");
    params["parent"] = json!("layer-1");
    server.ok(&key, "worker_spawn", params).await;
    let above = server.settled(&key, "app", "layer-2").await;
    assert_eq!(above["state"], "running", "{above}");
    assert_eq!(above["parent"], "layer-1");
    assert_eq!(above["base"], "layer-1");
    assert!(Path::new(above["path"].as_str().unwrap())
        .join("one.txt")
        .is_file());

    let orphan = server
        .refused(
            &key,
            "worker_spawn",
            json!({ "repo": "app", "branch": "x", "parent": "nobody" }),
        )
        .await;
    assert!(orphan.contains("no worker on `nobody`"), "{orphan}");
}

#[tokio::test]
async fn removing_a_worker_ends_its_session_and_worktree_but_keeps_work_unless_forced() {
    let (server, key) = with_repo().await;
    server.ok(&key, "worker_spawn", spawn("a")).await;
    let worker = server.settled(&key, "app", "a").await;
    let path = Path::new(worker["path"].as_str().unwrap()).to_path_buf();
    fs::write(path.join("notes.txt"), "not committed\n").unwrap();
    let rm = json!({ "repo": "app", "branch": "a" });

    let kept = server.refused(&key, "worker_rm", rm.clone()).await;
    assert!(kept.contains("--force"), "{kept}");
    assert!(path.join("notes.txt").is_file());

    // The repo can't be forgotten from under it either.
    let in_use = server
        .refused(&key, "repo_rm", json!({ "name": "app" }))
        .await;
    assert!(in_use.contains("1 worker"), "{in_use}");

    let mut forced = rm;
    forced["force"] = json!(true);
    server.ok(&key, "worker_rm", forced).await;
    assert!(!path.exists());
    assert!(!server.mux.sessions()[0].alive);
    let listed = server.ok(&key, "worker_ls", json!({})).await;
    assert_eq!(listed["workers"], json!([]));
    // The branch outlives its worker.
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    let branches = Command::new("git")
        .current_dir(&repo)
        .args(["branch", "--list", "a"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&branches.stdout).contains('a'));
    server.ok(&key, "repo_rm", json!({ "name": "app" })).await;
}

#[tokio::test]
async fn one_workspace_cannot_see_or_report_for_another_s_workers() {
    let (server, key) = with_repo().await;
    server.ok(&key, "worker_spawn", spawn("a")).await;
    let worker = server.settled(&key, "app", "a").await;

    let other = server.key("grace", "laptop").await;
    let listed = server.ok(&other, "worker_ls", json!({})).await;
    assert_eq!(listed["workers"], json!([]));
    let reported = server
        .refused(
            &other,
            "worker_report",
            json!({ "worker": worker["id"], "activity": "idle" }),
        )
        .await;
    assert!(reported.contains("no worker"), "{reported}");
}

#[tokio::test]
async fn a_worktree_that_was_already_there_is_not_the_worker_s_to_remove() {
    let (server, key) = with_repo().await;
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    common::git(&repo, &["worktree", "add", "-q", "-b", "mine", ".nit/mine"]);
    fs::write(repo.join(".nit/mine/work.txt"), "by hand\n").unwrap();

    server.ok(&key, "worker_spawn", spawn("mine")).await;
    let worker = server.settled(&key, "app", "mine").await;
    assert_eq!(worker["state"], "failed");
    assert!(worker.get("path").is_none(), "{worker}");
    let error = worker["error"].as_str().unwrap();
    assert!(error.contains("already exists"), "{error}");

    let rm = json!({ "repo": "app", "branch": "mine", "force": true });
    server.ok(&key, "worker_rm", rm).await;
    assert!(repo.join(".nit/mine/work.txt").is_file());
}

/// The real thing: a session in a tmux server of this test's own, which
/// it ends. Skipped where there is no tmux.
#[tokio::test]
async fn a_worker_runs_in_a_real_tmux_session_and_can_be_typed_into() {
    if Command::new("tmux").arg("-V").output().is_err() {
        eprintln!("skipped: no tmux");
        return;
    }
    let socket = format!("nit-test-{}", process::id());
    let tmux: Arc<dyn Multiplexer> = Arc::new(Tmux::new(Some(socket.clone())));
    let server = Server::on(tmux).await;
    let key = server.key("ada", "laptop").await;
    let path = server.git_repo("app");
    server
        .ok(&key, "repo_add", json!({ "name": "app", "path": path }))
        .await;

    // The "agent" writes what it was told and what it is typed.
    let params = json!({
        "repo": "app",
        "branch": "fix/a.b",
        "command": "sh -c 'echo \"$NIT_WORKER $1\" > started; read line; echo \"$line\" > typed; sleep 30' agent",
        "prompt": "do the thing",
    });
    server.ok(&key, "worker_spawn", params).await;
    let worker = server.settled(&key, "app", "fix/a.b").await;
    let outcome = async {
        assert_eq!(worker["state"], "running", "{worker}");
        assert_eq!(worker["mux"], "tmux");
        assert_eq!(worker["session"], "nit-app-fix-a-b");
        let dir = Path::new(worker["path"].as_str().unwrap());
        let started = wait_for(&dir.join("started")).await;
        assert_eq!(
            started.trim(),
            format!("{} do the thing", worker["id"].as_str().unwrap())
        );

        server
            .ok(
                &key,
                "worker_send",
                json!({ "repo": "app", "branch": "fix/a.b", "text": "hello agent" }),
            )
            .await;
        assert_eq!(wait_for(&dir.join("typed")).await.trim(), "hello agent");

        server
            .ok(
                &key,
                "worker_rm",
                json!({ "repo": "app", "branch": "fix/a.b", "force": true }),
            )
            .await;
        let gone = Tmux::new(Some(socket.clone()));
        assert!(!gone.alive("nit-app-fix-a-b").await.unwrap());
    };
    outcome.await;
    // This test's tmux server, and nothing else's.
    let _ = Command::new("tmux")
        .args(["-L", &socket, "kill-server"])
        .output();
}

async fn wait_for(file: &Path) -> String {
    for _ in 0..200 {
        if let Ok(text) = fs::read_to_string(file) {
            if !text.is_empty() {
                return text;
            }
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("{} never appeared", file.display());
}
