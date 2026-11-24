//! Repos, worktrees and workers through the real router: registering a
//! checkout, making worktrees in it, spawning agents in them, seeing how
//! they are doing, and taking them down.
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

/// A server with a key and a repo `app` registered.
async fn with_repo() -> (Server, String) {
    let server = Server::new().await;
    let key = server.key("laptop").await;
    let path = server.git_repo("app");
    server
        .ok(&key, "repo_add", json!({ "name": "app", "path": path }))
        .await;
    (server, key)
}

/// Whether a session's command starts the agent as `started` (its
/// variables, program and arguments) and ends by giving it `prompt`.
/// Between the two is the briefing, which has its own tests.
fn runs(command: &str, started: &str, prompt: &str) -> bool {
    let Some(at) = command.find(started) else {
        return false;
    };
    let rest = &command[at + started.len()..];
    rest.starts_with(" --append-system-prompt ") && command.ends_with(prompt)
}

fn spawn(branch: &str) -> Value {
    json!({ "repo": "app", "branch": branch })
}

#[tokio::test]
async fn a_repo_is_registered_by_name_at_its_checkout_s_root() {
    let server = Server::new().await;
    let key = server.key("laptop").await;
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
}

#[tokio::test]
async fn a_repo_that_is_not_one_is_refused_with_the_reason() {
    let server = Server::new().await;
    let key = server.key("laptop").await;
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

/// Two harnesses of the stand-in program and an agent on each, with
/// `opus` the default.
fn two_agents(bin: &str) -> String {
    format!(
        r#"
default = "opus"

[harnesses.own]
provider = "claude-code"
bin = "{bin}"

[harnesses.work]
provider = "claude-code"
bin = "{bin}"
config_dir = "/home/ada/.claude-work"

[agents.plain]
harness = "own"

[agents.opus]
harness = "work"
model = "opus"
"#
    )
}

#[tokio::test]
async fn a_spawn_that_names_no_agent_gets_the_machine_s_default() {
    let (server, key) = with_repo().await;
    let bin = server.harness("agent", "9.9.9");
    let bare = json!({ "repo": "app", "branch": "a", "prompt": "hi" });

    server.ok(&key, "worker_spawn", bare.clone()).await;
    let worker = server.settled(&key, "app", "a").await;
    assert_eq!(worker["agent"], "agent", "{worker}");
    let command = &server.mux.sessions()[0].command;
    assert!(runs(command, &format!(" '{bin}'"), " 'hi'"), "{command}");

    // The file is read at each spawn: no restart.
    server.agents(&two_agents(&bin));
    let mut second = bare;
    second["branch"] = json!("b");
    server.ok(&key, "worker_spawn", second).await;
    let worker = server.settled(&key, "app", "b").await;
    assert_eq!(worker["agent"], "opus", "{worker}");
    let command = &server.mux.sessions()[1].command;
    let started = format!("&& CLAUDE_CONFIG_DIR='/home/ada/.claude-work' '{bin}' '--model' 'opus'");
    assert!(runs(command, &started, " 'hi'"), "{command}");
}

#[tokio::test]
async fn a_spawn_can_name_an_agent_and_one_that_isn_t_there_is_refused() {
    let (server, key) = with_repo().await;
    let bin = server.harness("agent", "9.9.9");
    server.agents(&two_agents(&bin));

    let named = json!({ "repo": "app", "branch": "a", "agent": "plain" });
    let spawned = server.ok(&key, "worker_spawn", named).await;
    assert_eq!(spawned["agent"], "plain");
    server.settled(&key, "app", "a").await;
    let command = &server.mux.sessions()[0].command;
    assert!(runs(command, &format!("&& '{bin}'"), "\""), "{command}");

    let unknown = json!({ "repo": "app", "branch": "b", "agent": "codex" });
    let refused = server.refused(&key, "worker_spawn", unknown).await;
    assert!(refused.contains("no agent `codex`"), "{refused}");
    assert!(refused.contains("`opus`, `plain`"), "{refused}");
    // Nothing was made for it.
    let listed = server.ok(&key, "worktree_ls", json!({})).await;
    assert_eq!(listed["worktrees"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_repo_can_name_the_agent_its_workers_run() {
    let (server, key) = with_repo().await;
    let bin = server.harness("agent", "9.9.9");
    server.agents(&two_agents(&bin));
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    fs::write(repo.join("nit.toml"), "[agent]\nname = \"plain\"\n").unwrap();

    server.ok(&key, "worker_spawn", spawn("a")).await;
    assert_eq!(server.settled(&key, "app", "a").await["agent"], "plain");

    // The spawn's own choice is nearer.
    let mut named = spawn("b");
    named["agent"] = json!("opus");
    server.ok(&key, "worker_spawn", named).await;
    assert_eq!(server.settled(&key, "app", "b").await["agent"], "opus");
}

#[tokio::test]
async fn a_harness_that_is_missing_or_too_old_fails_the_spawn_saying_so() {
    let (server, key) = with_repo().await;
    let old = server.harness("old", "1.4.2");
    server.agents(&format!(
        "default = \"old\"\n\
         [harnesses.old]\nprovider = \"claude-code\"\nbin = \"{old}\"\n\
         [harnesses.gone]\nprovider = \"claude-code\"\nbin = \"/no/such/claude\"\n"
    ));

    server.ok(&key, "worker_spawn", spawn("a")).await;
    let worker = server.settled(&key, "app", "a").await;
    assert_eq!(worker["state"], "failed");
    assert_eq!(worker["phase"], "session");
    let error = worker["error"].as_str().unwrap();
    assert!(error.contains("claude-code 1.4.2"), "{error}");
    assert!(error.contains("needs 2.0.0 or newer"), "{error}");

    let mut gone = spawn("b");
    gone["agent"] = json!("gone");
    server.ok(&key, "worker_spawn", gone).await;
    let worker = server.settled(&key, "app", "b").await;
    assert_eq!(worker["state"], "failed");
    let error = worker["error"].as_str().unwrap();
    assert!(error.contains("could not run `/no/such/claude`"), "{error}");
    assert!(server.mux.sessions().is_empty());
}

#[tokio::test]
async fn a_broken_agents_file_fails_the_spawn_saying_why() {
    let (server, key) = with_repo().await;
    server.agents("[agents.work]\nharnes = \"claude\"\n");

    server.ok(&key, "worker_spawn", spawn("a")).await;
    let worker = server.settled(&key, "app", "a").await;
    assert_eq!(worker["state"], "failed");
    assert_eq!(worker["phase"], "session");
    let error = worker["error"].as_str().unwrap();
    assert!(error.contains("agents.toml"), "{error}");
    assert!(server.mux.sessions().is_empty());
}

#[tokio::test]
async fn a_worktree_is_made_and_tracked_with_no_agent_in_it() {
    let (server, key) = with_repo().await;
    let made = server
        .ok(
            &key,
            "worktree_create",
            json!({ "repo": "app", "branch": "feat/x" }),
        )
        .await;
    assert_eq!(made["state"], "starting");

    let worktree = server.settled(&key, "app", "feat/x").await;
    assert_eq!(worktree["state"], "ready", "{worktree}");
    assert!(worktree.get("agent").is_none(), "{worktree}");
    assert!(worktree.get("session").is_none(), "{worktree}");
    let path = worktree["path"].as_str().unwrap();
    assert!(Path::new(path).join("README.md").is_file());
    assert!(server.mux.sessions().is_empty());

    // It is a worktree, not a worker.
    let all = server.ok(&key, "worktree_ls", json!({})).await;
    assert_eq!(all["worktrees"].as_array().unwrap().len(), 1);
    let workers = server
        .ok(&key, "worktree_ls", json!({ "agents": true }))
        .await;
    assert_eq!(workers["worktrees"], json!([]));

    let twice = server
        .refused(
            &key,
            "worktree_create",
            json!({ "repo": "app", "branch": "feat/x" }),
        )
        .await;
    assert!(twice.contains("already tracks a worktree"), "{twice}");

    let rm = json!({ "repo": "app", "branch": "feat/x" });
    server.ok(&key, "worktree_rm", rm).await;
    assert!(!Path::new(path).exists());
}

#[tokio::test]
async fn a_spawn_uses_the_worktree_nit_already_tracks_for_the_branch() {
    let (server, key) = with_repo().await;
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    // Setup that leaves a mark each time it runs.
    fs::write(
        repo.join("nit.toml"),
        "[worktree]\non_create = \"echo ran >> setup.log\"\n",
    )
    .unwrap();
    server
        .ok(
            &key,
            "worktree_create",
            json!({ "repo": "app", "branch": "a" }),
        )
        .await;
    let made = server.settled(&key, "app", "a").await;
    let path = Path::new(made["path"].as_str().unwrap()).to_path_buf();

    let mut params = spawn("a");
    params["prompt"] = json!("carry on");
    server.ok(&key, "worker_spawn", params).await;
    let worker = server.settled(&key, "app", "a").await;
    assert_eq!(worker["state"], "running", "{worker}");
    assert_eq!(worker["id"], made["id"]);
    assert_eq!(server.mux.sessions()[0].cwd, path);
    // The worktree's own setup was not run again.
    assert_eq!(fs::read_to_string(path.join("setup.log")).unwrap(), "ran\n");

    // With an agent running it is taken.
    let busy = server.refused(&key, "worker_spawn", spawn("a")).await;
    assert!(busy.contains("already has a worker on `a`"), "{busy}");
}

#[tokio::test]
async fn an_agent_that_exited_can_be_started_again_in_the_same_worktree() {
    let (server, key) = with_repo().await;
    server.ok(&key, "worker_spawn", spawn("a")).await;
    let first = server.settled(&key, "app", "a").await;
    let env = server
        .state
        .place
        .data_dir
        .join("workers")
        .join(format!("{}.env", first["id"].as_str().unwrap()));
    let old_key = fs::read_to_string(&env).unwrap();
    server.mux.end(first["session"].as_str().unwrap());
    assert_eq!(server.settled(&key, "app", "a").await["state"], "exited");

    server.ok(&key, "worker_spawn", spawn("a")).await;
    let second = server.settled(&key, "app", "a").await;
    assert_eq!(second["state"], "running", "{second}");
    assert_ne!(second["session"], first["session"]);
    assert_eq!(server.mux.sessions().len(), 2);
    // The first session's key is dead: the file holds a new one.
    assert_ne!(fs::read_to_string(&env).unwrap(), old_key);
    let keys = server.local("key_ls", json!({})).await["result"]["keys"].clone();
    let live = keys
        .as_array()
        .unwrap()
        .iter()
        .filter(|k| k["name"] == "worker:app/a" && k.get("revoked_at").is_none())
        .count();
    assert_eq!(live, 1, "{keys}");
}

#[tokio::test]
async fn a_worktree_can_be_asked_for_by_a_directory_in_the_repo() {
    let server = Server::new().await;
    let key = server.key("laptop").await;
    // Not registered: it is, under its directory's name.
    let path = server.git_repo("side-project");
    fs::create_dir_all(Path::new(&path).join("src")).unwrap();
    let made = server
        .ok(
            &key,
            "worktree_create",
            json!({ "path": format!("{path}/src"), "branch": "a" }),
        )
        .await;
    assert_eq!(made["repo"], "side-project");
    server.settled(&key, "side-project", "a").await;
    let repos = server.ok(&key, "repo_ls", json!({})).await;
    assert_eq!(repos["repos"][0]["path"], path);

    let here = server
        .ok(&key, "worktree_ls", json!({ "path": path }))
        .await;
    assert_eq!(here["worktrees"].as_array().unwrap().len(), 1);
    server
        .ok(&key, "worktree_rm", json!({ "path": path, "branch": "a" }))
        .await;

    let neither = server
        .refused(&key, "worktree_create", json!({ "branch": "b" }))
        .await;
    assert!(neither.contains("give `repo`"), "{neither}");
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
    let bin = server.harness("agent", "9.9.9");
    assert!(
        runs(
            &session.command,
            &format!(" '{bin}'"),
            r" 'fix Ada'\''s login bug'"
        ),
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
        .place
        .data_dir
        .join("workers")
        .join(format!("{id}.env"));
    let text = fs::read_to_string(&env).unwrap();
    assert!(text.contains(&format!("NIT_WORKER='{id}'")), "{text}");
    let socket = server.state.place.socket.display();
    assert!(text.contains(&format!("NIT_SOCKET='{socket}'")), "{text}");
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
        .ok(&key, "worktree_rm", json!({ "repo": "app", "branch": "a" }))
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
    assert!(orphan.contains("no worktree for `nobody`"), "{orphan}");
}

#[tokio::test]
async fn removing_a_worker_ends_its_session_and_worktree_but_keeps_work_unless_forced() {
    let (server, key) = with_repo().await;
    server.ok(&key, "worker_spawn", spawn("a")).await;
    let worker = server.settled(&key, "app", "a").await;
    let path = Path::new(worker["path"].as_str().unwrap()).to_path_buf();
    fs::write(path.join("notes.txt"), "not committed\n").unwrap();
    let rm = json!({ "repo": "app", "branch": "a" });

    let kept = server.refused(&key, "worktree_rm", rm.clone()).await;
    assert!(kept.contains("--force"), "{kept}");
    assert!(path.join("notes.txt").is_file());

    // The repo can't be forgotten from under it either.
    let in_use = server
        .refused(&key, "repo_rm", json!({ "name": "app" }))
        .await;
    assert!(in_use.contains("1 worktree"), "{in_use}");

    let mut forced = rm;
    forced["force"] = json!(true);
    server.ok(&key, "worktree_rm", forced).await;
    assert!(!path.exists());
    assert!(!server.mux.sessions()[0].alive);
    let listed = server.ok(&key, "worktree_ls", json!({})).await;
    assert_eq!(listed["worktrees"], json!([]));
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
    server.ok(&key, "worktree_rm", rm).await;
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
    let key = server.key("laptop").await;
    let path = server.git_repo("app");
    server
        .ok(&key, "repo_add", json!({ "name": "app", "path": path }))
        .await;

    // The stand-in harness writes what it was told and what it is typed.
    let params = json!({
        "repo": "app",
        "branch": "fix/a.b",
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
                "worktree_rm",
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
