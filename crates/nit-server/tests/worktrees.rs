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
use uuid::Uuid;

use common::Server;
use nit_core::config::Provider;
use nit_server::mux::{Multiplexer, Tmux};
use nit_server::worktrees::{AgentRun, Worktree};

/// A server with a key and a repo `app` registered.
async fn with_repo() -> Server {
    let server = Server::new().await;
    let path = server.git_repo("app");
    server
        .ok("repo_add", json!({ "name": "app", "path": path }))
        .await;
    server
}

/// `app`'s section of the config, after what is there already.
fn configure_app(server: &Server, section: &str) {
    let file = server.state.paths.config_file();
    let mut text = fs::read_to_string(&file).unwrap_or_default();
    text.push_str(&format!("\n[repos.app]\n{section}"));
    fs::write(file, text).unwrap();
}

/// Whether `command` starts the agent `started`, in a session of its
/// own, told `prompt` (as quoted) and then of its task thread.
fn runs(command: &str, started: &str, prompt: &str) -> bool {
    let Some(at) = command.find(started) else {
        return false;
    };
    let rest = &command[at + started.len()..];
    let told = format!(" --{}", prompt.trim_end_matches('\''));
    rest.starts_with(" --session-id '")
        && rest.contains("' --append-system-prompt ")
        && command.contains(&told)
        && command.contains("this task is thread")
}

fn spawn(branch: &str) -> Value {
    json!({ "repo": "app", "branch": branch })
}

#[tokio::test]
async fn a_repo_is_registered_by_name_at_its_checkout_s_root() {
    let server = Server::new().await;
    let path = server.git_repo("app");
    fs::create_dir_all(Path::new(&path).join("src")).unwrap();

    // From anywhere inside it.
    let added = server
        .ok(
            "repo_add",
            json!({ "name": "app", "path": format!("{path}/src") }),
        )
        .await;
    assert_eq!(added["path"], path);

    let listed = server.ok("repo_ls", json!({})).await;
    assert_eq!(listed["repos"][0]["name"], "app");
}

#[tokio::test]
async fn a_repo_that_is_not_one_is_refused_with_the_reason() {
    let server = Server::new().await;
    let path = server.git_repo("app");

    let relative = server
        .refused("repo_add", json!({ "name": "app", "path": "app" }))
        .await;
    assert!(relative.contains("not absolute"), "{relative}");

    let missing = server
        .refused(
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
        .refused("repo_add", json!({ "name": "app", "path": plain }))
        .await;
    assert!(not_git.contains("not inside a git repository"), "{not_git}");

    let bad_name = server
        .refused("repo_add", json!({ "name": "My App", "path": path }))
        .await;
    assert!(bad_name.contains("not a repo name"), "{bad_name}");

    server
        .ok("repo_add", json!({ "name": "app", "path": path }))
        .await;
    let twice = server
        .refused("repo_add", json!({ "name": "app", "path": path }))
        .await;
    assert!(twice.contains("already a repo"), "{twice}");
}

/// Two harnesses of the stand-in program and an agent on each, with
/// `opus` the default.
fn two_agents(server: &Server, bin: &str) -> String {
    let own = server.claude_dir();
    let work = format!("{own}-work");
    format!(
        r#"
default = "opus"

[harnesses.own]
provider = "claude-code"
bin = "{bin}"
config_dir = "{own}"

[harnesses.work]
provider = "claude-code"
bin = "{bin}"
config_dir = "{work}"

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
    let server = with_repo().await;
    let bin = server.harness("agent", "9.9.9");
    let bare = json!({ "repo": "app", "branch": "a", "prompt": "hi" });

    server.ok("worker_spawn", bare.clone()).await;
    let worker = server.settled("app", "a").await;
    assert_eq!(worker["agent"], "agent", "{worker}");
    let command = &server.mux.sessions()[0].command;
    assert!(runs(command, &format!(" '{bin}'"), " 'hi'"), "{command}");

    // The file is read at each spawn: no restart.
    server.agents(&two_agents(&server, &bin));
    let mut second = bare;
    second["branch"] = json!("b");
    server.ok("worker_spawn", second).await;
    let worker = server.settled("app", "b").await;
    assert_eq!(worker["agent"], "opus", "{worker}");
    let command = &server.mux.sessions()[1].command;
    let work = format!("{}-work", server.claude_dir());
    let started = format!("&& CLAUDE_CONFIG_DIR='{work}' '{bin}' '--model' 'opus'");
    assert!(runs(command, &started, " 'hi'"), "{command}");
}

#[tokio::test]
async fn a_spawn_can_name_an_agent_and_one_that_isn_t_there_is_refused() {
    let server = with_repo().await;
    let bin = server.harness("agent", "9.9.9");
    server.agents(&two_agents(&server, &bin));

    let named = json!({ "repo": "app", "branch": "a", "agent": "plain" });
    let spawned = server.ok("worker_spawn", named).await;
    assert_eq!(spawned["agent"], "plain");
    server.settled("app", "a").await;
    let command = &server.mux.sessions()[0].command;
    // No prompt: the line ends with what every worker is given, and
    // there is no task.
    let ending = Provider::ClaudeCode.mcp_words().unwrap();
    let started = format!(
        "&& CLAUDE_CONFIG_DIR='{}' '{bin}' --session-id '",
        server.claude_dir()
    );
    assert!(command.contains(&started), "{command}");
    assert!(command.ends_with(&ending), "{command}");
    assert!(!command.contains("this task is thread"), "{command}");

    let unknown = json!({ "repo": "app", "branch": "b", "agent": "codex" });
    let refused = server.refused("worker_spawn", unknown).await;
    assert!(refused.contains("no agent `codex`"), "{refused}");
    assert!(refused.contains("`opus`, `plain`"), "{refused}");
    // Nothing was made for it.
    let listed = server.ok("worktree_ls", json!({})).await;
    assert_eq!(listed["worktrees"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_repo_can_name_the_agent_its_workers_run() {
    let server = with_repo().await;
    let bin = server.harness("agent", "9.9.9");
    server.agents(&two_agents(&server, &bin));
    configure_app(&server, "agent = \"plain\"\n");

    server.ok("worker_spawn", spawn("a")).await;
    assert_eq!(server.settled("app", "a").await["agent"], "plain");

    // The spawn's own choice is nearer.
    let mut named = spawn("b");
    named["agent"] = json!("opus");
    server.ok("worker_spawn", named).await;
    assert_eq!(server.settled("app", "b").await["agent"], "opus");
}

#[tokio::test]
async fn a_harness_that_is_missing_or_too_old_refuses_the_spawn_saying_so() {
    let server = with_repo().await;
    let old = server.harness("old", "1.4.2");
    let dir = server.claude_dir();
    server.agents(&format!(
        "default = \"old\"\n\
         [harnesses.old]\nprovider = \"claude-code\"\nbin = \"{old}\"\nconfig_dir = \"{dir}\"\n\
         [harnesses.gone]\nprovider = \"claude-code\"\nbin = \"/no/such/claude\"\n\
         config_dir = \"{dir}\"\n"
    ));

    let error = server.refused("worker_spawn", spawn("a")).await;
    assert!(error.contains("claude-code 1.4.2"), "{error}");
    assert!(error.contains("needs 2.0.0 or newer"), "{error}");

    let mut gone = spawn("b");
    gone["agent"] = json!("gone");
    let error = server.refused("worker_spawn", gone).await;
    assert!(error.contains("could not run `/no/such/claude`"), "{error}");
    // Nothing was made for either.
    assert!(server.mux.sessions().is_empty());
    let listed = server.ok("worktree_ls", json!({})).await;
    assert!(
        listed["worktrees"].as_array().unwrap().is_empty(),
        "{listed}"
    );
}

#[tokio::test]
async fn a_harness_without_nit_s_hooks_as_this_nit_writes_them_refuses_the_spawn() {
    let server = with_repo().await;
    let settings = Path::new(&server.claude_dir()).join("settings.json");
    fs::remove_file(&settings).unwrap();
    let error = server.refused("worker_spawn", spawn("a")).await;
    assert!(error.contains("nit's hooks are missing"), "{error}");
    assert!(error.contains("nit config agent setup"), "{error}");

    // Another nit's hooks are not this one's.
    fs::write(
        &settings,
        r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"nit hook idle --old"}]}]}}"#,
    )
    .unwrap();
    let error = server.refused("worker_spawn", spawn("a")).await;
    assert!(error.contains("nit's hooks are outdated"), "{error}");
    let listed = server.ok("worktree_ls", json!({})).await;
    assert!(
        listed["worktrees"].as_array().unwrap().is_empty(),
        "{listed}"
    );
}

#[tokio::test]
async fn a_broken_config_file_refuses_the_spawn_saying_why() {
    let server = with_repo().await;
    server.agents("[agents.work]\nharnes = \"claude\"\n");

    let error = server.refused("worker_spawn", spawn("a")).await;
    assert!(error.contains("config.toml"), "{error}");
    assert!(server.mux.sessions().is_empty());
}

#[tokio::test]
async fn a_worktree_is_made_and_tracked_with_no_agent_in_it() {
    let server = with_repo().await;
    let made = server
        .ok(
            "worktree_create",
            json!({ "repo": "app", "branch": "feat/x" }),
        )
        .await;
    assert_eq!(made["state"], "starting");

    let worktree = server.settled("app", "feat/x").await;
    assert_eq!(worktree["state"], "ready", "{worktree}");
    assert!(worktree.get("agent").is_none(), "{worktree}");
    assert!(worktree.get("session").is_none(), "{worktree}");
    let path = worktree["path"].as_str().unwrap();
    assert!(Path::new(path).join("README.md").is_file());
    assert!(server.mux.sessions().is_empty());

    // It is a worktree, not a worker.
    let all = server.ok("worktree_ls", json!({})).await;
    assert_eq!(all["worktrees"].as_array().unwrap().len(), 1);
    let workers = server.ok("worktree_ls", json!({ "agents": true })).await;
    assert_eq!(workers["worktrees"], json!([]));

    let twice = server
        .refused(
            "worktree_create",
            json!({ "repo": "app", "branch": "feat/x" }),
        )
        .await;
    assert!(twice.contains("already tracks a worktree"), "{twice}");

    let rm = json!({ "repo": "app", "branch": "feat/x" });
    server.ok("worktree_rm", rm).await;
    assert!(!Path::new(path).exists());
}

#[tokio::test]
async fn a_spawn_uses_the_worktree_nit_already_tracks_for_the_branch() {
    let server = with_repo().await;
    // Setup that leaves a mark each time it runs.
    configure_app(&server, "on_create = \"echo ran >> setup.log\"\n");
    server
        .ok("worktree_create", json!({ "repo": "app", "branch": "a" }))
        .await;
    let made = server.settled("app", "a").await;
    let path = Path::new(made["path"].as_str().unwrap()).to_path_buf();

    let mut params = spawn("a");
    params["prompt"] = json!("carry on");
    server.ok("worker_spawn", params).await;
    let worker = server.settled("app", "a").await;
    assert_eq!(worker["state"], "running", "{worker}");
    assert_eq!(worker["id"], made["id"]);
    assert_eq!(server.mux.sessions()[0].cwd, path);
    // The worktree's own setup was not run again.
    assert_eq!(fs::read_to_string(path.join("setup.log")).unwrap(), "ran\n");

    // With an agent running it is taken.
    let busy = server.refused("worker_spawn", spawn("a")).await;
    assert!(busy.contains("already has a worker on `a`"), "{busy}");
}

#[tokio::test]
async fn an_agent_that_exited_can_be_started_again_in_the_same_worktree() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("a")).await;
    let first = server.settled("app", "a").await;
    server.mux.end(first["session"].as_str().unwrap());
    assert_eq!(server.settled("app", "a").await["state"], "exited");

    server.ok("worker_spawn", spawn("a")).await;
    let second = server.settled("app", "a").await;
    assert_eq!(second["state"], "running", "{second}");
    assert_ne!(second["session"], first["session"]);
    assert_eq!(server.mux.sessions().len(), 2);
}

#[tokio::test]
async fn a_worktree_can_be_asked_for_by_a_directory_in_the_repo() {
    let server = Server::new().await;
    // Not registered: it is, under its directory's name.
    let path = server.git_repo("side-project");
    fs::create_dir_all(Path::new(&path).join("src")).unwrap();
    let made = server
        .ok(
            "worktree_create",
            json!({ "path": format!("{path}/src"), "branch": "a" }),
        )
        .await;
    assert_eq!(made["repo"], "side-project");
    server.settled("side-project", "a").await;
    let repos = server.ok("repo_ls", json!({})).await;
    assert_eq!(repos["repos"][0]["path"], path);

    let here = server.ok("worktree_ls", json!({ "path": path })).await;
    assert_eq!(here["worktrees"].as_array().unwrap().len(), 1);
    server
        .ok("worktree_rm", json!({ "path": path, "branch": "a" }))
        .await;

    let neither = server
        .refused("worktree_create", json!({ "branch": "b" }))
        .await;
    assert!(neither.contains("give `repo`"), "{neither}");
}

#[tokio::test]
async fn a_spawn_makes_a_worktree_and_starts_the_agent_in_it_with_the_prompt() {
    let server = with_repo().await;
    let mut params = spawn("fix/login");
    params["prompt"] = json!("fix Ada's login bug");
    let spawned = server.ok("worker_spawn", params).await;
    assert_eq!(spawned["state"], "starting");

    let worker = server.settled("app", "fix/login").await;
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
async fn a_worker_is_given_nit_s_mcp_server_whatever_its_harness_has_installed() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("a")).await;
    server.settled("app", "a").await;
    let command = &server.mux.sessions()[0].command;
    let (_, after) = command
        .split_once(" --mcp-config '")
        .unwrap_or_else(|| panic!("no --mcp-config: {command}"));
    let (config, _) = after.split_once('\'').unwrap();
    let config: Value = serde_json::from_str(config).unwrap();
    assert_eq!(
        config["mcpServers"]["nit"],
        json!({ "type": "stdio", "command": "nit", "args": ["mcp", "serve"] })
    );
}

#[tokio::test]
async fn a_worker_s_session_is_told_where_to_report_and_which_worker_it_is() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("a")).await;
    let worker = server.settled("app", "a").await;
    let id = worker["id"].as_str().unwrap();

    // The environment is a file only this user can read, not part of
    // the command.
    let command = &server.mux.sessions()[0].command;
    assert!(!command.contains("nit_"), "{command}");
    let env = server.state.paths.workers_dir().join(format!("{id}.env"));
    let text = fs::read_to_string(&env).unwrap();
    assert!(text.contains(&format!("NIT_WORKER='{id}'")), "{text}");
    let socket = server.state.paths.socket().display();
    assert!(text.contains(&format!("NIT_SOCKET='{socket}'")), "{text}");
    assert_eq!(
        fs::metadata(&env).unwrap().permissions().mode() & 0o777,
        0o600
    );

    // What `nit hook waiting` does.
    server
        .ok(
            "worker_report",
            json!({ "worker": id, "activity": "waiting" }),
        )
        .await;
    let now = server.settled("app", "a").await;
    assert_eq!(now["activity"], "waiting");
}

#[tokio::test]
async fn a_hook_that_says_its_session_is_what_the_worker_is_resumed_by() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("a")).await;
    let worker = server.settled("app", "a").await;
    let id = worker["id"].as_str().unwrap();
    let minted = worker["harness_session"].as_str().unwrap();

    // A hook that says no session leaves the one nit gave it.
    server
        .ok(
            "worker_report",
            json!({ "worker": id, "activity": "working" }),
        )
        .await;
    let now = server.settled("app", "a").await;
    assert_eq!(now["harness_session"], minted);

    // A harness that names its own sessions says which one this is.
    let theirs = "88b3bbca-fd02-4247-8bd0-e0d6171561c7";
    server
        .ok(
            "worker_report",
            json!({ "worker": id, "activity": "working", "session": theirs }),
        )
        .await;
    let now = server.settled("app", "a").await;
    assert_eq!(now["harness_session"], theirs);

    let refused = server
        .refused(
            "worker_report",
            json!({ "worker": id, "activity": "working", "session": "latest" }),
        )
        .await;
    assert!(refused.contains("`latest` is not an id"), "{refused}");
}

#[tokio::test]
async fn a_harness_that_names_its_sessions_is_not_marked_used_without_one() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("a")).await;
    let worker = server.settled("app", "a").await;
    let id = Uuid::parse_str(worker["id"].as_str().unwrap()).unwrap();
    let minted = Uuid::new_v4();

    let mut row = Worktree::find_by_id(id, &server.state.db)
        .await
        .unwrap()
        .unwrap();
    row.record_run(
        &AgentRun {
            agent: "neon".into(),
            harness: "agy".into(),
            provider: Provider::Antigravity,
            bin: "agy".into(),
            config_dir: None,
            key_file: None,
            line: "'agy'".into(),
            model: None,
        },
        minted,
        &server.state.db,
    )
    .await
    .unwrap();

    // A report with no session leaves the session unused, so a restart
    // will not try to resume under the id nit minted.
    server
        .ok(
            "worker_report",
            json!({ "worker": id.to_string(), "activity": "working" }),
        )
        .await;
    let row = Worktree::find_by_id(id, &server.state.db)
        .await
        .unwrap()
        .unwrap();
    assert!(!row.session_used());
    assert_eq!(row.harness_session(), Some(minted));

    // Once a hook reports the harness's own session id, it is used and
    // kept for resume.
    let theirs = Uuid::new_v4();
    server
        .ok(
            "worker_report",
            json!({ "worker": id.to_string(), "activity": "working", "session": theirs.to_string() }),
        )
        .await;
    let row = Worktree::find_by_id(id, &server.state.db)
        .await
        .unwrap()
        .unwrap();
    assert!(row.session_used());
    assert_eq!(row.harness_session(), Some(theirs));
}

#[tokio::test]
async fn a_starting_session_s_hook_is_told_the_worker_s_system_prompt() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("a")).await;
    let worker = server.settled("app", "a").await;
    let id = worker["id"].as_str().unwrap();

    let told = server.ok("worker_prompt", json!({ "worker": id })).await;
    let file = server
        .state
        .paths
        .workers_dir()
        .join(format!("{id}.prompt.md"));
    let prompt = fs::read_to_string(file).unwrap();
    assert!(!prompt.trim().is_empty());
    assert_eq!(told["prompt"], prompt);
}

#[tokio::test]
async fn a_branch_has_one_worker_however_many_times_it_is_spawned() {
    let server = with_repo().await;
    let (first, second) = tokio::join!(
        server.rpc("/rpc", "worker_spawn", spawn("a")),
        server.rpc("/rpc", "worker_spawn", spawn("a")),
    );
    let failures: Vec<Value> = [first.json(), second.json()]
        .into_iter()
        .filter(|r| !r["error"].is_null())
        .collect();
    assert_eq!(failures.len(), 1, "{failures:?}");
    let message = failures[0]["error"]["message"].as_str().unwrap();
    assert!(message.contains("already has a worker on `a`"), "{message}");

    server.settled("app", "a").await;
    assert_eq!(server.mux.sessions().len(), 1);
}

#[tokio::test]
async fn a_failed_on_create_is_recorded_with_its_output_and_the_worktree_is_kept() {
    let server = with_repo().await;
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    configure_app(
        &server,
        "on_create = \"echo no such registry >&2; exit 3\"\n",
    );

    server.ok("worker_spawn", spawn("a")).await;
    let worker = server.settled("app", "a").await;
    assert_eq!(worker["state"], "failed");
    assert_eq!(worker["phase"], "worktree");
    let error = worker["error"].as_str().unwrap();
    assert!(error.contains("no such registry"), "{error}");
    assert!(Path::new(worker["path"].as_str().unwrap()).is_dir());
    assert!(server.mux.sessions().is_empty());

    // It is in the way until removed, then the branch can be tried again.
    let again = server.refused("worker_spawn", spawn("a")).await;
    assert!(again.contains("already has a worker"), "{again}");
    server
        .ok("worktree_rm", json!({ "repo": "app", "branch": "a" }))
        .await;
    assert!(!repo.join(".nit").join("a").exists());
}

#[tokio::test]
async fn a_session_that_will_not_start_fails_the_worker_and_keeps_its_worktree() {
    let server = with_repo().await;
    server.mux.refuse("no server running");
    server.ok("worker_spawn", spawn("a")).await;
    let worker = server.settled("app", "a").await;
    assert_eq!(worker["state"], "failed");
    assert_eq!(worker["phase"], "session");
    assert!(worker["error"]
        .as_str()
        .unwrap()
        .contains("no server running"));

    // The worktree is fine, so the agent can be tried again in it.
    assert!(Path::new(worker["path"].as_str().unwrap()).is_dir());
}

#[tokio::test]
async fn a_worker_whose_session_ended_is_seen_as_exited_when_it_is_next_read() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("a")).await;
    let worker = server.settled("app", "a").await;
    server.mux.end(worker["session"].as_str().unwrap());

    let after = server.settled("app", "a").await;
    assert_eq!(after["state"], "exited");
    let opened = server
        .refused("worker_open", json!({ "repo": "app", "branch": "a" }))
        .await;
    assert!(opened.contains("it is exited"), "{opened}");
}

#[tokio::test]
async fn a_running_worker_s_session_is_opened_by_a_command_you_run() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("a")).await;
    let worker = server.settled("app", "a").await;
    let opening = server
        .ok("worker_open", json!({ "repo": "app", "branch": "a" }))
        .await;
    assert_eq!(
        opening["command"],
        json!(["memory", "open", worker["session"]])
    );
    assert_eq!(opening["takes_terminal"], false);
}

#[tokio::test]
async fn a_spawn_opens_the_worker_s_task_thread_and_a_nudge_is_said_in_it() {
    let server = with_repo().await;
    let mut params = spawn("a");
    params["prompt"] = json!("fix the login");
    server.ok("worker_spawn", params).await;
    server.settled("app", "a").await;

    let listed = server.ok("thread_ls", json!({})).await;
    let task = &listed["threads"][0];
    assert_eq!(task["task"], true, "{task}");
    assert_eq!(task["messages"][0]["body"], "fix the login");
    // The agent was given it as it started: it waits on its answer.
    assert_eq!(task["state"], "delivered");
    let command = &server.mux.sessions()[0].command;
    assert!(command.contains(task["id"].as_str().unwrap()), "{command}");

    let sent = server
        .ok(
            "worker_send",
            json!({ "repo": "app", "branch": "a", "text": "also run the tests" }),
        )
        .await;
    assert_eq!(sent["thread"], task["id"]);
    let task = server
        .ok("thread_get", json!({ "thread": sent["thread"] }))
        .await;
    assert_eq!(task["messages"][1]["body"], "also run the tests");
    assert!(task["messages"][1]["snapshot"].is_string(), "{task}");

    // A worker started with nothing to do has no task to say it in.
    server.ok("worker_spawn", spawn("b")).await;
    server.settled("app", "b").await;
    let refused = server
        .refused(
            "worker_send",
            json!({ "repo": "app", "branch": "b", "text": "hello" }),
        )
        .await;
    assert!(refused.contains("no task thread"), "{refused}");
}

#[tokio::test]
async fn a_worker_can_stack_on_another_s_branch_and_report_to_it() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("layer-1")).await;
    let below = server.settled("app", "layer-1").await;
    // Something only layer 1 has.
    let below_path = Path::new(below["path"].as_str().unwrap());
    fs::write(below_path.join("one.txt"), "1\n").unwrap();
    common::git(below_path, &["add", "."]);
    common::git(below_path, &["commit", "--quiet", "-m", "layer 1"]);

    let mut params = spawn("layer-2");
    params["base"] = json!("layer-1");
    params["parent"] = json!("layer-1");
    server.ok("worker_spawn", params).await;
    let above = server.settled("app", "layer-2").await;
    assert_eq!(above["state"], "running", "{above}");
    assert_eq!(above["parent"], "layer-1");
    assert_eq!(above["base"], "layer-1");
    assert!(Path::new(above["path"].as_str().unwrap())
        .join("one.txt")
        .is_file());

    let orphan = server
        .refused(
            "worker_spawn",
            json!({ "repo": "app", "branch": "x", "parent": "nobody" }),
        )
        .await;
    assert!(orphan.contains("no worktree for `nobody`"), "{orphan}");
}

#[tokio::test]
async fn removing_a_worker_ends_its_session_and_worktree_but_keeps_work_unless_forced() {
    let server = with_repo().await;
    server.ok("worker_spawn", spawn("a")).await;
    let worker = server.settled("app", "a").await;
    let path = Path::new(worker["path"].as_str().unwrap()).to_path_buf();
    fs::write(path.join("notes.txt"), "not committed\n").unwrap();
    let rm = json!({ "repo": "app", "branch": "a" });

    let kept = server.refused("worktree_rm", rm.clone()).await;
    assert!(kept.contains("--force"), "{kept}");
    assert!(path.join("notes.txt").is_file());

    // The repo can't be forgotten from under it either.
    let in_use = server.refused("repo_rm", json!({ "name": "app" })).await;
    assert!(in_use.contains("1 worktree"), "{in_use}");

    let mut forced = rm;
    forced["force"] = json!(true);
    server.ok("worktree_rm", forced).await;
    assert!(!path.exists());
    assert!(!server.mux.sessions()[0].alive);
    let listed = server.ok("worktree_ls", json!({})).await;
    assert_eq!(listed["worktrees"], json!([]));
    // The branch outlives its worker.
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    let branches = Command::new("git")
        .current_dir(&repo)
        .args(["branch", "--list", "a"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&branches.stdout).contains('a'));
    server.ok("repo_rm", json!({ "name": "app" })).await;
}

#[tokio::test]
async fn a_worktree_that_was_already_there_is_not_the_worker_s_to_remove() {
    let server = with_repo().await;
    let repo = server.dir.path().canonicalize().unwrap().join("app");
    common::git(&repo, &["worktree", "add", "-q", "-b", "mine", ".nit/mine"]);
    fs::write(repo.join(".nit/mine/work.txt"), "by hand\n").unwrap();

    server.ok("worker_spawn", spawn("mine")).await;
    let worker = server.settled("app", "mine").await;
    assert_eq!(worker["state"], "failed");
    assert!(worker.get("path").is_none(), "{worker}");
    let error = worker["error"].as_str().unwrap();
    assert!(error.contains("already exists"), "{error}");

    let rm = json!({ "repo": "app", "branch": "mine", "force": true });
    server.ok("worktree_rm", rm).await;
    assert!(repo.join(".nit/mine/work.txt").is_file());
}

/// The real thing: a session in a tmux server of this test's own, which
/// it ends. Skipped where there is no tmux.
#[tokio::test]
async fn a_worker_runs_in_a_real_tmux_session() {
    if Command::new("tmux").arg("-V").output().is_err() {
        eprintln!("skipped: no tmux");
        return;
    }
    let socket = format!("nit-test-{}", process::id());
    let tmux: Arc<dyn Multiplexer> = Arc::new(Tmux::new(Some(socket.clone())));
    let server = Server::on(tmux).await;
    let path = server.git_repo("app");
    server
        .ok("repo_add", json!({ "name": "app", "path": path }))
        .await;

    // The stand-in harness writes what it was told and what it is typed.
    let params = json!({
        "repo": "app",
        "branch": "fix/a.b",
        "prompt": "do the thing",
    });
    server.ok("worker_spawn", params).await;
    let worker = server.settled("app", "fix/a.b").await;
    let outcome = async {
        assert_eq!(worker["state"], "running", "{worker}");
        assert_eq!(worker["mux"], "tmux");
        assert_eq!(worker["session"], "nit-app-fix-a-b");
        let dir = Path::new(worker["path"].as_str().unwrap());
        let started = wait_for(&dir.join("started")).await;
        let told = format!("{} do the thing", worker["id"].as_str().unwrap());
        assert!(started.starts_with(&told), "{started}");

        server
            .ok(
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

#[tokio::test]
async fn a_removed_worker_s_snapshots_are_kept_until_the_repo_is_pruned() {
    let server = with_repo().await;
    for branch in ["gone", "here"] {
        server.ok("worker_spawn", spawn(branch)).await;
        server.settled("app", branch).await;
        // A diff opened is a snapshot kept.
        server
            .ok("worktree_diff", json!({ "repo": "app", "branch": branch }))
            .await;
    }
    let gone = json!({ "repo": "app", "branch": "gone", "force": true });
    server.ok("worktree_rm", gone).await;

    let looked = server
        .ok("repo_prune", json!({ "repo": "app", "dry_run": true }))
        .await;
    assert_eq!(
        (&looked["workers"], &looked["snapshots"], &looked["kept"]),
        (&json!(1), &json!(1), &json!(1)),
        "{looked}"
    );
    let pruned = server.ok("repo_prune", json!({ "repo": "app" })).await;
    assert_eq!(pruned["workers"], 1, "{pruned}");
    let again = server.ok("repo_prune", json!({ "repo": "app" })).await;
    assert_eq!((&again["workers"], &again["kept"]), (&json!(0), &json!(1)));
}
