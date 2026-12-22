//! nit's semantics, end to end: a real daemon, real tmux sessions, the
//! real hooks and MCP bridge, and a mock agent in place of Claude Code
//! ([`mock_agent`]) that the test tells what to do. Everything here is
//! what you or an agent can do through procedures; the TUI is left out.
//!
//! The test binary is also the mock agent: run with `NIT_MOCK_AGENT`
//! set, it is that instead (so `harness = false`, and this `main`).
//!
//!   cargo test -p nit --test semantics            # all of them
//!   cargo test -p nit --test semantics -- review  # those whose name has `review`

mod mock_agent;
mod world;

use std::env;
use std::fs;
use std::panic;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime};

use serde_json::json;

use nit_api::events::Change;
use nit_cli::cli::client::Client;

use world::{eventually, Agent, World};

fn main() -> ExitCode {
    if env::var_os("NIT_MOCK_AGENT").is_some() {
        mock_agent::main();
        return ExitCode::SUCCESS;
    }
    let tmux = Command::new("tmux").arg("-V").output();
    if !tmux.is_ok_and(|out| out.status.success()) {
        eprintln!("semantics: skipped, there is no tmux");
        return ExitCode::SUCCESS;
    }
    let filters: Vec<String> = env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .collect();
    let chosen: Vec<&(&str, fn())> = TESTS
        .iter()
        .filter(|(name, _)| filters.is_empty() || filters.iter().any(|f| name.contains(f.as_str())))
        .collect();
    println!("running {} semantics tests", chosen.len());
    let results: Vec<(&str, bool)> = thread::scope(|scope| {
        let running: Vec<_> = chosen
            .iter()
            .map(|(name, test)| {
                (
                    *name,
                    scope.spawn(move || panic::catch_unwind(test).is_ok()),
                )
            })
            .collect();
        running
            .into_iter()
            .map(|(name, handle)| (name, handle.join().unwrap_or(false)))
            .collect()
    });
    let failed: Vec<&str> = results
        .iter()
        .filter(|(_, ok)| !ok)
        .map(|(n, _)| *n)
        .collect();
    for (name, ok) in &results {
        println!("test {name} ... {}", if *ok { "ok" } else { "FAILED" });
    }
    if failed.is_empty() {
        println!("semantics: {} passed", results.len());
        ExitCode::SUCCESS
    } else {
        println!("semantics: {} failed: {}", failed.len(), failed.join(", "));
        ExitCode::FAILURE
    }
}

macro_rules! tests {
    ($($name:ident),* $(,)?) => {
        const TESTS: &[(&str, fn())] = &[$((stringify!($name), $name)),*];
    };
}

tests![
    a_spawned_agent_is_told_its_task_and_where_it_is_and_reports_its_turn,
    the_agent_reaches_nit_s_tools_through_the_mcp_server_it_was_started_with,
    a_comment_on_a_working_agent_waits_until_it_stops_and_then_keeps_it_going,
    a_comment_on_an_idle_agent_is_typed_into_its_session,
    an_answer_waits_on_you_in_the_inbox_and_your_reply_goes_back_to_the_agent,
    an_agent_that_stops_without_answering_is_held_then_its_thread_goes_to_you,
    a_resolution_names_the_commit_that_did_it,
    a_worker_records_the_harness_and_session_it_was_started_in,
    a_comment_for_a_worker_whose_agent_exited_resumes_its_session,
    a_spawn_on_a_worker_whose_agent_exited_resumes_it_with_the_new_prompt,
    a_worker_told_nothing_yet_is_started_again_in_the_same_session,
    changing_an_agent_s_harness_changes_new_workers_not_one_already_started,
    a_spawn_cannot_give_a_worker_another_agent,
    no_worker_starts_or_resumes_without_nit_s_hooks,
    a_session_nit_did_not_start_can_read_threads_but_not_answer_them,
    a_manual_session_reaches_the_non_default_daemon_that_ran_setup,
    comments_in_a_review_are_held_until_it_is_sent_then_given_together,
    a_permission_prompt_is_waiting_on_you_until_a_tool_runs,
    an_agent_cannot_answer_another_worker_s_thread,
    an_agent_lists_only_its_own_worker_s_threads,
    a_nudge_is_the_next_message_in_the_task_and_is_answered_there,
    an_agent_s_prompts_and_tool_calls_are_kept_as_steps,
    a_worktree_made_by_hand_becomes_a_worker_resuming_its_session_where_it_is,
    a_new_agent_is_started_in_a_worktree_given_to_nit,
    nit_is_not_given_a_main_checkout_a_detached_head_a_tracked_branch_or_a_session_it_cannot_resume,
    a_worker_given_no_session_resumes_the_newest_had_there_and_says_which,
    a_session_had_under_your_own_config_is_copied_to_the_harness_s_and_left_where_it_was,
    nit_is_not_given_a_worktree_with_no_session_or_one_its_harness_still_runs_in,
    a_client_listening_hears_its_worker_change_as_the_agent_exits,
    a_repo_s_untracked_worktrees_are_listed_with_their_sessions_and_listing_tracks_none,
    a_conversation_had_in_the_main_checkout_moves_into_a_new_worktree_and_is_told_from_where,
    a_conversation_is_moved_only_when_named_and_not_while_its_harness_still_runs_where_it_was_had,
];

/// The notice an agent got names `thread`.
fn names(prompt: &serde_json::Value, thread: &str) -> bool {
    prompt["text"].as_str().is_some_and(|t| t.contains(thread))
}

/// The worker's task thread: opened at spawn with its prompt.
fn task(world: &World, agent: &Agent) -> String {
    let listed = world.rpc("thread_ls", json!({}));
    let task = listed["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["task"] == true && t["worktree"] == json!(agent.worker));
    task.expect("no task thread")["id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// The agent answers its task, as it must before it stops: the thread
/// it was opened with.
fn answer_task(world: &World, agent: &Agent) -> String {
    let task = task(world, agent);
    agent
        .call("thread_say", json!({ "thread": task, "body": "done" }))
        .unwrap();
    task
}

/// The prompt was `text`, then what nit says of the task thread.
fn told(prompt: &serde_json::Value, via: &str, text: &str) -> bool {
    prompt["via"] == via
        && prompt["text"]
            .as_str()
            .is_some_and(|t| t.starts_with(text) && t.contains("this task is thread"))
}

/// Long enough for nit to have done something it should not have.
fn a_moment() {
    thread::sleep(Duration::from_millis(1500));
}

fn a_spawned_agent_is_told_its_task_and_where_it_is_and_reports_its_turn() {
    let world = World::new();
    let agent = world.spawn("feat", "rename two");
    let look = agent.look();
    assert!(told(&look["prompts"][0], "start", "rename two"), "{look}");
    let task = task(&world, &agent);
    assert!(names(&look["prompts"][0], &task), "{look}");
    assert_eq!(world.thread(&task)["state"], "delivered");
    let system = look["system_prompt"].as_str().unwrap();
    assert!(system.contains("feat"), "{system}");
    assert_eq!(look["env"]["NIT_WORKER"], json!(agent.worker));
    assert_eq!(
        look["cwd"].as_str().map(Into::into),
        Some(world.worktree(&agent))
    );
    world.activity_is(&agent, "working");
    // It answers its task before it stops, as any thread.
    let held = agent.stop().expect("let stop with its task unanswered");
    assert!(held.contains(&task), "{held}");
    answer_task(&world, &agent);
    assert_eq!(world.thread(&task)["state"], "answered");
    assert_eq!(agent.stop(), None);
    world.activity_is(&agent, "idle");
}

fn the_agent_reaches_nit_s_tools_through_the_mcp_server_it_was_started_with() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    let tools = agent.tools();
    for tool in ["thread_ls", "thread_get", "thread_say", "thread_close"] {
        assert!(tools.iter().any(|t| t == tool), "{tool} not in {tools:?}");
    }
    let config = &agent.look()["mcp_config"];
    assert_eq!(
        config["mcpServers"]["nit"]["args"],
        json!(["mcp", "serve"]),
        "{config}"
    );
}

fn a_comment_on_a_working_agent_waits_until_it_stops_and_then_keeps_it_going() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    world.activity_is(&agent, "working");
    answer_task(&world, &agent);
    let thread = world.comment(&agent, "why two?");
    a_moment();
    assert_eq!(agent.prompts().len(), 1, "typed into a working agent");
    assert_eq!(world.thread(&thread)["state"], "pending");

    let held = agent.stop().expect("held at its stop");
    assert!(held.contains(&thread), "{held}");
    world.activity_is(&agent, "working");
    assert_eq!(world.thread(&thread)["state"], "delivered");
    // You reading it is not the agent reading it.
    assert_eq!(world.thread(&thread)["agent_read_at"], json!(null));

    let read = agent
        .call("thread_get", json!({ "thread": thread }))
        .unwrap();
    assert!(read.to_string().contains("why two?"), "{read}");
    // Read and unanswered, while it works: what it is on.
    assert!(world.thread(&thread)["agent_read_at"].is_string());
    agent
        .call(
            "thread_say",
            json!({ "thread": thread, "body": "it was one too few" }),
        )
        .unwrap();
    assert_eq!(world.thread(&thread)["state"], "answered");
    assert_eq!(agent.stop(), None);
    world.activity_is(&agent, "idle");
}

fn a_comment_on_an_idle_agent_is_typed_into_its_session() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    answer_task(&world, &agent);
    agent.stop();
    world.activity_is(&agent, "idle");
    let thread = world.comment(&agent, "why two?");
    let typed = agent.prompt(2);
    assert_eq!(typed["via"], "typed", "{typed}");
    assert!(names(&typed, &thread), "{typed}");
    world.activity_is(&agent, "working");
    assert_eq!(world.thread(&thread)["state"], "delivered");
}

fn an_answer_waits_on_you_in_the_inbox_and_your_reply_goes_back_to_the_agent() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    answer_task(&world, &agent);
    agent.stop();
    world.activity_is(&agent, "idle");
    let thread = world.comment(&agent, "why two?");
    agent.prompt(2);
    agent
        .call(
            "thread_say",
            json!({ "thread": thread, "body": "should it be deux?" }),
        )
        .unwrap();
    assert_eq!(agent.stop(), None);
    let inbox = world.rpc("inbox", json!({}));
    assert!(inbox["threads"].to_string().contains(&thread), "{inbox}");

    world.rpc("thread_seen", json!({ "thread": thread }));
    let inbox = world.rpc("inbox", json!({}));
    assert!(!inbox["threads"].to_string().contains(&thread), "{inbox}");

    world.rpc(
        "thread_say",
        json!({ "thread": thread, "body": "yes, deux" }),
    );
    let again = agent.prompt(3);
    // Given again: not read yet, whatever it read before.
    assert_eq!(world.thread(&thread)["agent_read_at"], json!(null));
    assert!(names(&again, &thread), "{again}");
    let read = agent
        .call("thread_get", json!({ "thread": thread }))
        .unwrap();
    assert!(read.to_string().contains("yes, deux"), "{read}");
}

fn an_agent_that_stops_without_answering_is_held_then_its_thread_goes_to_you() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    world.activity_is(&agent, "working");
    answer_task(&world, &agent);
    let thread = world.comment(&agent, "why two?");
    assert!(
        agent.stop().is_some_and(|r| r.contains(&thread)),
        "not given it"
    );
    for held in 1..=3 {
        let reason = agent
            .stop()
            .unwrap_or_else(|| panic!("not held at stop {held}"));
        assert!(
            reason.contains("not answered") && reason.contains(&thread),
            "{reason}"
        );
    }
    assert_eq!(agent.stop(), None, "held a fourth time");
    world.activity_is(&agent, "idle");
    let thread = world.thread(&thread);
    assert_eq!(thread["state"], "answered", "{thread}");
    assert_eq!(
        thread["messages"].as_array().unwrap().last().unwrap()["author"],
        "nit"
    );
}

fn a_resolution_names_the_commit_that_did_it() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    answer_task(&world, &agent);
    agent.stop();
    let thread = world.comment(&agent, "rename two to deux");
    agent.prompt(2);
    agent.sh("sed -i.bak s/two/deux/ src/lib.rs && rm src/lib.rs.bak");
    agent.sh("git -c user.name=a -c user.email=a@a -c commit.gpgsign=false commit -qam deux");
    let commit = agent.sh("git rev-parse HEAD").trim().to_string();
    agent
        .call(
            "thread_close",
            json!({
                "thread": thread, "outcome": "resolved", "reason": "renamed it", "commit": commit,
            }),
        )
        .unwrap();
    let thread = world.thread(&thread);
    assert_eq!(thread["state"], "resolved", "{thread}");
    assert_eq!(thread["addressed_by"], json!(commit), "{thread}");
}

/// The agent exits, ending its session, and nit has seen it.
fn exited(world: &World, agent: &Agent) {
    agent.exit();
    eventually("the worker is seen as exited", || {
        (world.worker(&agent.worker)["state"] == "exited").then_some(())
    });
}

fn a_client_listening_hears_its_worker_change_as_the_agent_exits() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    let mut changes = Client::new(&world.socket()).listen().unwrap();
    assert_eq!(changes.next(), Some(Change::Lagged {}));
    let (heard, hearing) = mpsc::channel();
    thread::spawn(move || {
        for change in changes {
            if heard.send(change).is_err() {
                return;
            }
        }
    });
    agent.exit();
    // Heard as it happens (the daemon looks at running sessions on its
    // own), and read again on hearing it.
    let worker = json!(agent.worker);
    loop {
        let change = hearing
            .recv_timeout(Duration::from_secs(15))
            .expect("the worker's exit is heard");
        if let Change::Worker { worker: id, .. } = &change {
            if json!(id) == worker && world.worker(&agent.worker)["state"] == "exited" {
                return;
            }
        }
    }
}

fn a_worker_records_the_harness_and_session_it_was_started_in() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    let worker = world.worker(&agent.worker);
    assert_eq!(worker["harness"], "mock", "{worker}");
    let look = agent.look();
    assert_eq!(look["session"], worker["harness_session"], "{look}");
    assert_eq!(look["resumed"], false);
    // Its hooks report from that session.
    let hooks = look["hooks"].as_array().unwrap();
    assert!(!hooks.is_empty());
}

fn a_comment_for_a_worker_whose_agent_exited_resumes_its_session() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    let before = agent.look();
    answer_task(&world, &agent);
    agent.stop();
    exited(&world, &agent);
    let thread = world.comment(&agent, "one more thing");
    let resumed = agent.prompt(2);
    assert_eq!(resumed["via"], "resume", "{resumed}");
    assert!(names(&resumed, &thread), "{resumed}");
    let look = agent.look();
    assert_ne!(look["pid"], before["pid"]);
    assert_eq!(look["session"], before["session"]);
    assert_eq!(look["resumed"], true);
    // It still knows what it was first told.
    assert!(told(&look["prompts"][0], "start", "go"), "{look}");
    world.activity_is(&agent, "working");
    agent
        .call("thread_say", json!({ "thread": thread, "body": "on it" }))
        .unwrap();
}

fn a_spawn_on_a_worker_whose_agent_exited_resumes_it_with_the_new_prompt() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    let session = agent.look()["session"].clone();
    exited(&world, &agent);
    let again = world.spawn("feat", "and then this");
    assert_eq!(again.worker, agent.worker);
    let look = again.look();
    assert_eq!(look["session"], session);
    assert!(
        told(&look["prompts"][1], "resume", "and then this"),
        "{look}"
    );
    // Said in the same task thread, not a new one.
    let task = world.thread(&task(&world, &again));
    let said: Vec<&str> = task["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["body"].as_str().unwrap())
        .collect();
    assert_eq!(said, ["go", "and then this"]);
}

fn a_worker_told_nothing_yet_is_started_again_in_the_same_session() {
    let world = World::new();
    let worker = world.rpc("worker_spawn", json!({ "repo": "app", "branch": "feat" }));
    let agent = world.agent(worker["id"].as_str().unwrap());
    let session = agent.look()["session"].clone();
    // Nothing was said, so there is nothing to resume.
    exited(&world, &agent);
    world.comment(&agent, "now something");
    let look = agent.look();
    assert_eq!(look["resumed"], false, "{look}");
    assert_eq!(look["session"], session, "{look}");
    assert_eq!(agent.prompt(1)["via"], "start");
}

fn changing_an_agent_s_harness_changes_new_workers_not_one_already_started() {
    let world = World::new();
    let first = world.spawn("one", "go");
    let cc = first.look()["env"]["CLAUDE_CONFIG_DIR"].clone();
    assert_eq!(first.look()["flavor"], "a");
    world.switch_harness();

    exited(&world, &first);
    world.comment(&first, "carry on");
    first.prompt(2);
    let look = first.look();
    assert_eq!(look["resumed"], true, "{look}");
    assert_eq!(look["flavor"], "a", "resumed in another harness: {look}");
    assert_eq!(look["env"]["CLAUDE_CONFIG_DIR"], cc);
    assert_eq!(world.worker(&first.worker)["harness"], "mock");

    let second = world.spawn("two", "go");
    let look = second.look();
    assert_eq!(look["flavor"], "b", "{look}");
    assert_eq!(world.worker(&second.worker)["harness"], "other");
}

fn a_spawn_cannot_give_a_worker_another_agent() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    exited(&world, &agent);
    world.add_agent("sonnet");
    let refused = world
        .try_rpc(
            "worker_spawn",
            json!({ "repo": "app", "branch": "feat", "agent": "sonnet" }),
        )
        .unwrap_err();
    assert!(
        refused.contains("runs `mock` and is resumed in it"),
        "{refused}"
    );
    // The same agent, or none named, is the worker resumed.
    world.rpc(
        "worker_spawn",
        json!({ "repo": "app", "branch": "feat", "agent": "mock", "prompt": "more" }),
    );
    assert_eq!(agent.prompt(2)["via"], "resume");
}

fn no_worker_starts_or_resumes_without_nit_s_hooks() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    exited(&world, &agent);
    world.remove_hooks();

    let refused = world
        .try_rpc(
            "worker_spawn",
            json!({ "repo": "app", "branch": "new", "prompt": "go" }),
        )
        .unwrap_err();
    assert!(refused.contains("nit's hooks are missing"), "{refused}");
    let refused = world
        .try_rpc(
            "worker_spawn",
            json!({ "repo": "app", "branch": "feat", "prompt": "go" }),
        )
        .unwrap_err();
    assert!(refused.contains("nit's hooks are missing"), "{refused}");

    // A comment would resume it: it fails, saying why, and is not started.
    world.comment(&agent, "come back");
    let worker = eventually("the worker fails", || {
        let worker = world.worker(&agent.worker);
        (worker["state"] == "failed").then_some(worker)
    });
    assert!(
        worker["error"]
            .as_str()
            .unwrap()
            .contains("nit's hooks are missing"),
        "{worker}"
    );
}

fn a_manual_session_reaches_the_non_default_daemon_that_ran_setup() {
    let world = World::new();
    let answers = world.mcp_from_installed_config(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-03-26", "capabilities": {},
            "clientInfo": { "name": "hand", "version": "0" },
        } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "repo_ls", "arguments": {},
        } }),
    ]);
    let listed = answers.iter().find(|a| a["id"] == 2).unwrap();
    assert!(
        listed["result"]["isError"] != true,
        "repo_ls failed: {listed}"
    );
    let text = listed["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("\"app\""), "{text}");
}

fn a_session_nit_did_not_start_can_read_threads_but_not_answer_them() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    let thread = world.comment(&agent, "why two?");
    let call = |id: u64, tool: &str, args: serde_json::Value| {
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
                "params": { "name": tool, "arguments": args } })
    };
    let answers = world.mcp_outside_a_worker(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        call(2, "thread_get", json!({ "thread": thread })),
        call(3, "thread_say", json!({ "thread": thread, "body": "me!" })),
    ]);
    assert!(
        answers[1].to_string().contains("why two?"),
        "{}",
        answers[1]
    );
    let refused = answers[2].to_string();
    assert!(refused.contains("not a nit worker"), "{refused}");
    assert_eq!(world.thread(&thread)["state"], "pending");
}

fn comments_in_a_review_are_held_until_it_is_sent_then_given_together() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    answer_task(&world, &agent);
    agent.stop();
    world.activity_is(&agent, "idle");
    let review = world.rpc("review_start", json!({ "repo": "app", "branch": "feat" }));
    let one = world.comment(&agent, "first");
    let two = world.comment(&agent, "second");
    a_moment();
    assert_eq!(
        agent.prompts().len(),
        1,
        "given a comment of a review not sent"
    );
    assert_eq!(agent.stop(), None, "held for a review not sent");

    world.rpc("review_send", json!({ "review": review["id"] }));
    let given = agent.prompt(2);
    assert!(names(&given, &one) && names(&given, &two), "{given}");
    assert_eq!(agent.prompts().len(), 2, "given them apart");
}

fn a_permission_prompt_is_waiting_on_you_until_a_tool_runs() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    world.activity_is(&agent, "working");
    agent.notify("permission_prompt");
    world.activity_is(&agent, "waiting");
    agent.notify("idle_prompt");
    a_moment();
    assert_eq!(
        world.worker(&agent.worker)["activity"],
        "waiting",
        "a notification nit doesn't install for"
    );
    agent.sh("true");
    world.activity_is(&agent, "working");
}

fn an_agent_cannot_answer_another_worker_s_thread() {
    let world = World::new();
    let one = world.spawn("one", "go");
    let two = world.spawn("two", "go");
    let thread = world.comment(&one, "for one");
    let answered = two.call("thread_say", json!({ "thread": thread, "body": "me!" }));
    assert!(answered.is_err(), "two answered one's thread: {answered:?}");
    assert_eq!(world.thread(&thread)["state"], "pending");
}

fn an_agent_lists_only_its_own_worker_s_threads() {
    let world = World::new();
    let one = world.spawn("one", "go");
    let two = world.spawn("two", "go");
    let mine = world.comment(&one, "for one");
    let theirs = world.comment(&two, "for two");
    let listed = one.call("thread_ls", json!({})).unwrap();
    let ids: Vec<&str> = listed["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&mine.as_str()), "{listed}");
    assert!(ids.contains(&task(&world, &one).as_str()), "{listed}");
    assert!(!ids.contains(&theirs.as_str()), "{listed}");
    let elsewhere = one.call("thread_ls", json!({ "repo": "app", "branch": "two" }));
    assert!(elsewhere.is_err(), "one listed two's: {elsewhere:?}");
}

fn a_nudge_is_the_next_message_in_the_task_and_is_answered_there() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    let task = answer_task(&world, &agent);
    assert_eq!(agent.stop(), None);
    world.activity_is(&agent, "idle");

    let sent = world.rpc(
        "worker_send",
        json!({ "repo": "app", "branch": "feat", "text": "also negatives" }),
    );
    assert_eq!(sent["thread"], json!(task));
    let typed = agent.prompt(2);
    assert_eq!(typed["via"], "typed", "{typed}");
    assert!(names(&typed, &task), "{typed}");
    let held = agent.stop().expect("let stop with the nudge unanswered");
    assert!(held.contains(&task), "{held}");
    agent
        .call("thread_say", json!({ "thread": task, "body": "handled" }))
        .unwrap();
    assert_eq!(agent.stop(), None);
    let messages = world.thread(&task)["messages"].clone();
    assert_eq!(messages.as_array().unwrap().len(), 4, "{messages}");
    assert_eq!(messages[2]["body"], "also negatives");
}

fn an_agent_s_prompts_and_tool_calls_are_kept_as_steps() {
    let world = World::new();
    let agent = world.spawn("feat", "go");
    let out = agent.sh("echo hello\necho again");
    assert_eq!(out, "hello\nagain\n");
    assert!(agent.try_sh("exit 3").is_err());
    agent.call("thread_ls", json!({})).unwrap();

    let read = world.rpc("worker_steps", json!({ "repo": "app", "branch": "feat" }));
    let steps = read["steps"].as_array().unwrap();
    let seen: Vec<(String, String, String)> = steps
        .iter()
        .map(|s| {
            let word = |field: &str| s[field].as_str().unwrap_or("").to_string();
            (word("kind"), word("tool"), word("status"))
        })
        .collect();
    let seen: Vec<(&str, &str, &str)> = seen
        .iter()
        .map(|(k, t, s)| (k.as_str(), t.as_str(), s.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            ("prompt", "", ""),
            ("tool", "Bash", "ok"),
            ("tool", "Bash", "failed"),
            ("tool", "mcp__nit__thread_ls", "ok"),
        ],
        "{read}"
    );
    assert!(steps[0]["text"].as_str().unwrap().starts_with("go"));
    let echo = &steps[1];
    assert_eq!(echo["subject"], "echo hello");
    assert_eq!(echo["input"]["command"], "echo hello\necho again");
    assert_eq!(echo["output"]["stdout"], "hello\nagain\n");
    assert_eq!(steps[2]["subject"], "exit 3");

    // The card shows the last of them.
    let card = world.worker(&agent.worker);
    assert_eq!(card["step"]["tool"], "mcp__nit__thread_ls", "{card}");
}

fn a_worktree_made_by_hand_becomes_a_worker_resuming_its_session_where_it_is() {
    let world = World::new();
    let path = world.worktree_by_hand("by-hand", Some("feat"));
    let session = "3f2b8c1e-0d4a-4c7e-9b1f-6a5d2e8c7b40";
    world.session_by_hand(&path, session, "rename two");
    let worker = world.rpc(
        "worker_attach",
        json!({ "path": path.join("src"), "session": session }),
    );
    assert_eq!(worker["branch"], "feat", "{worker}");
    let agent = world.agent(worker["id"].as_str().unwrap());
    let resumed = agent.prompt(2);
    assert!(
        told(&resumed, "resume", "You are now a nit worker"),
        "{resumed}"
    );
    let look = agent.look();
    assert_eq!(look["session"], session, "{look}");
    assert_eq!(look["resumed"], true, "{look}");
    // What it was told by hand is still its own.
    assert_eq!(look["prompts"][0]["text"], "rename two", "{look}");
    assert_eq!(look["cwd"].as_str().map(Into::into), Some(path.clone()));
    assert_eq!(look["env"]["NIT_WORKER"], json!(agent.worker));
    let system = look["system_prompt"].as_str().unwrap();
    assert!(system.contains("feat"), "{system}");
    assert!(agent.tools().iter().any(|t| t == "thread_say"));

    // It is a worker like any other, where it was made.
    let tracked = world.worker(&agent.worker);
    assert_eq!(tracked["path"].as_str().map(Into::into), Some(path));
    assert_eq!(tracked["harness_session"], session, "{tracked}");
    let task = task(&world, &agent);
    assert!(names(&resumed, &task), "{resumed}");
    let held = agent.stop().expect("let stop with its task unanswered");
    assert!(held.contains(&task), "{held}");
}

fn a_new_agent_is_started_in_a_worktree_given_to_nit() {
    let world = World::new();
    let path = world.worktree_by_hand("by-hand", Some("feat"));
    let worker = world.rpc(
        "worker_attach",
        json!({ "path": path, "new": true, "say": "take it from here" }),
    );
    let agent = world.agent(worker["id"].as_str().unwrap());
    assert!(
        told(&agent.prompt(1), "start", "take it from here"),
        "{}",
        agent.look()
    );
    assert_eq!(agent.look()["resumed"], false);
    let task = world.thread(&task(&world, &agent));
    assert_eq!(task["messages"][0]["author"], "you", "{task}");
}

fn nit_is_not_given_a_main_checkout_a_detached_head_a_tracked_branch_or_a_session_it_cannot_resume()
{
    let world = World::new();
    let attach = |args: serde_json::Value| world.try_rpc("worker_attach", args).unwrap_err();

    let refused = attach(json!({ "path": world.main_checkout(), "new": true }));
    assert!(refused.contains("main checkout"), "{refused}");

    let detached = world.worktree_by_hand("detached", None);
    let refused = attach(json!({ "path": detached, "new": true }));
    assert!(refused.contains("detached HEAD"), "{refused}");

    let elsewhere = world.unregistered_worktree();
    let refused = attach(json!({ "path": elsewhere, "new": true }));
    assert!(
        refused.contains("not a repo the config declares"),
        "{refused}"
    );

    let path = world.worktree_by_hand("by-hand", Some("feat"));
    let refused = attach(json!({
        "path": path, "session": "3f2b8c1e-0d4a-4c7e-9b1f-6a5d2e8c7b40",
    }));
    assert!(refused.contains("has no session"), "{refused}");
    let refused = attach(
        json!({ "path": path, "session": "3f2b8c1e-0d4a-4c7e-9b1f-6a5d2e8c7b40", "new": true }),
    );
    assert!(refused.contains("not both"), "{refused}");

    // Nothing of those was tracked.
    let listed = world.rpc("worktree_ls", json!({}));
    assert_eq!(listed["worktrees"], json!([]), "{listed}");

    world.rpc("worktree_attach", json!({ "path": path }));
    let refused = attach(json!({ "path": path, "new": true }));
    assert!(refused.contains("already tracks"), "{refused}");
}

fn a_worker_given_no_session_resumes_the_newest_had_there_and_says_which() {
    let world = World::new();
    let path = world.worktree_by_hand("by-hand", Some("feat"));
    let older = "3f2b8c1e-0d4a-4c7e-9b1f-6a5d2e8c7b40";
    let newer = "9a1c2b3d-4e5f-4a6b-8c7d-0e1f2a3b4c5d";
    let file = world.session_by_hand(&path, older, "rename two");
    let an_hour_ago = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(an_hour_ago)
        .unwrap();
    world.session_by_hand(&path, newer, "fix the login\nthen the logout");

    let worker = world.rpc("worker_attach", json!({ "path": path }));
    let session = &worker["session"];
    assert_eq!(session["id"], newer, "{worker}");
    assert_eq!(session["newest"], true, "{worker}");
    assert_eq!(session["first_prompt"], "fix the login", "{worker}");
    assert!(session["written_at"].is_string(), "{worker}");
    assert!(session.get("copied_from").is_none(), "{worker}");
    let agent = world.agent(worker["id"].as_str().unwrap());
    agent.prompt(2);
    let look = agent.look();
    assert_eq!(look["session"], newer, "{look}");
    assert_eq!(look["resumed"], true, "{look}");
}

fn a_session_had_under_your_own_config_is_copied_to_the_harness_s_and_left_where_it_was() {
    let world = World::new();
    // The harness has its own config dir, cc2; the person's own is cc.
    world.switch_harness();
    let path = world.worktree_by_hand("by-hand", Some("feat"));
    let session = "3f2b8c1e-0d4a-4c7e-9b1f-6a5d2e8c7b40";
    let own = world.session_by_hand_in("cc", &path, session, "rename two");
    let beside = own.with_extension("");
    fs::create_dir_all(beside.join("subagents")).unwrap();
    fs::write(beside.join("subagents/a.jsonl"), "{}\n").unwrap();

    let out = world.nit(&["worker", "attach", path.to_str().unwrap()]);
    assert!(out.contains(session), "{out}");
    assert!(out.contains("rename two"), "{out}");
    assert!(out.contains("copied from"), "{out}");

    let copy = world
        .root()
        .join("cc2/projects")
        .join(own.parent().unwrap().file_name().unwrap())
        .join(format!("{session}.jsonl"));
    assert!(copy.exists(), "not copied to {}", copy.display());
    assert!(copy.with_extension("").join("subagents/a.jsonl").exists());
    // A copy, not a move.
    assert!(own.exists());
    assert!(beside.join("subagents/a.jsonl").exists());

    let listed = world.rpc("worktree_ls", json!({}));
    let id = listed["worktrees"][0]["id"].as_str().unwrap().to_string();
    let agent = world.agent(&id);
    agent.prompt(2);
    let look = agent.look();
    assert_eq!(look["session"], session, "{look}");
    assert_eq!(look["prompts"][0]["text"], "rename two", "{look}");
}

fn nit_is_not_given_a_worktree_with_no_session_or_one_its_harness_still_runs_in() {
    let world = World::new();
    let path = world.worktree_by_hand("by-hand", Some("feat"));
    let refused = world
        .try_rpc("worker_attach", json!({ "path": path }))
        .unwrap_err();
    assert!(refused.contains("no Claude Code session"), "{refused}");
    assert!(refused.contains("looked in"), "{refused}");
    assert!(
        refused.contains(&world.root().join("cc/projects").display().to_string()),
        "{refused}"
    );

    world.session_by_hand(&path, "3f2b8c1e-0d4a-4c7e-9b1f-6a5d2e8c7b40", "rename two");
    let mut own = world.program_in("claude", &path.join("src"));
    let refused = world
        .try_rpc("worker_attach", json!({ "path": path }))
        .unwrap_err();
    own.kill().unwrap();
    own.wait().unwrap();
    assert!(refused.contains("claude (pid"), "{refused}");
    assert!(refused.contains("is running in"), "{refused}");
    let listed = world.rpc("worktree_ls", json!({}));
    assert_eq!(listed["worktrees"], json!([]), "{listed}");

    // Stopped, it is given.
    world.rpc("worker_attach", json!({ "path": path }));
}

fn a_repo_s_untracked_worktrees_are_listed_with_their_sessions_and_listing_tracks_none() {
    let world = World::new();
    // The harness has its own config dir, cc2; the person's own is cc.
    world.switch_harness();
    world.worktree_by_hand("quiet", Some("quiet"));
    let busy = world.worktree_by_hand("busy", Some("busy"));
    world.worktree_by_hand("detached", None);
    let given = world.worktree_by_hand("given", Some("given"));
    world.rpc("worktree_attach", json!({ "path": given }));
    let older = "3f2b8c1e-0d4a-4c7e-9b1f-6a5d2e8c7b40";
    let newer = "9a1c2b3d-4e5f-4a6b-8c7d-0e1f2a3b4c5d";
    let file = world.session_by_hand_in("cc2", &busy, older, "rename two");
    let an_hour_ago = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(an_hour_ago)
        .unwrap();
    world.session_by_hand_in("cc", &busy, newer, "fix the login");

    let listed = world.rpc("worktree_strays", json!({ "repo": "app" }));
    let strays = listed["strays"].as_array().unwrap();
    // Not the main checkout, the detached one, or the one given to nit;
    // the one with the newest session first.
    let branches: Vec<&str> = strays
        .iter()
        .map(|s| s["branch"].as_str().unwrap())
        .collect();
    assert_eq!(branches, ["busy", "quiet"], "{listed}");
    assert_eq!(
        strays[0]["path"].as_str().map(Into::into),
        Some(busy.clone())
    );
    assert!(!strays[0]["head"].as_str().unwrap().is_empty(), "{listed}");
    let sessions = strays[0]["sessions"].as_array().unwrap();
    let seen: Vec<(&str, &str, bool)> = sessions
        .iter()
        .map(|s| {
            (
                s["id"].as_str().unwrap(),
                s["first_prompt"].as_str().unwrap(),
                s["copied"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [(newer, "fix the login", true), (older, "rename two", false)],
        "{listed}"
    );
    assert_eq!(strays[1]["sessions"], json!([]), "{listed}");

    // Listing them tracked nothing.
    let tracked = world.rpc("worktree_ls", json!({}));
    let tracked: Vec<&str> = tracked["worktrees"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["branch"].as_str().unwrap())
        .collect();
    assert_eq!(tracked, ["given"]);

    let refused = world
        .try_rpc("worktree_strays", json!({ "repo": "nope" }))
        .unwrap_err();
    assert!(refused.contains("nope"), "{refused}");
}

fn a_conversation_had_in_the_main_checkout_moves_into_a_new_worktree_and_is_told_from_where() {
    let world = World::new();
    let main = world.main_checkout().canonicalize().unwrap();
    let session = "3f2b8c1e-0d4a-4c7e-9b1f-6a5d2e8c7b40";
    let own = world.session_by_hand(&main, session, "rename two");

    let out = world.nit(&[
        "worker",
        "attach",
        "--from-session",
        session,
        "app",
        "feat",
        "--say",
        "then three",
    ]);
    assert!(out.contains(session), "{out}");
    assert!(
        out.contains(&format!("moved from {}", main.display())),
        "{out}"
    );

    let listed = world.rpc("worktree_ls", json!({}));
    let worker = &listed["worktrees"][0];
    assert_eq!(worker["branch"], "feat", "{listed}");
    let agent = world.agent(worker["id"].as_str().unwrap());
    let resumed = agent.prompt(2);
    assert_eq!(resumed["via"], "resume", "{resumed}");
    let text = resumed["text"].as_str().unwrap();
    let new = main.join(".nit/feat");
    assert!(text.starts_with("This conversation has moved"), "{text}");
    assert!(
        text.contains(&format!("had in {}", main.display())),
        "{text}"
    );
    assert!(text.contains(&new.display().to_string()), "{text}");
    assert!(text.contains("then three"), "{text}");
    let task = world.thread(&task(&world, &agent));
    assert_eq!(task["messages"][0]["author"], "you", "{task}");
    assert!(
        task["messages"][0]["body"]
            .as_str()
            .is_some_and(|body| body.contains("has moved")),
        "{task}"
    );

    // It resumes the conversation it had, in the new worktree.
    let look = agent.look();
    assert_eq!(look["session"], session, "{look}");
    assert_eq!(look["resumed"], true, "{look}");
    assert_eq!(look["prompts"][0]["text"], "rename two", "{look}");
    assert_eq!(look["cwd"].as_str().map(PathBuf::from), Some(new));
    // A copy: the main checkout's own is left as it was.
    assert!(own.exists());
    assert_eq!(fs::read_to_string(&own).unwrap().lines().count(), 1);
}

fn a_conversation_is_moved_only_when_named_and_not_while_its_harness_still_runs_where_it_was_had() {
    let world = World::new();
    let main = world.main_checkout().canonicalize().unwrap();
    let move_in = |args: serde_json::Value| world.try_rpc("worker_move_in", args).unwrap_err();

    let refused = move_in(json!({ "repo": "app", "branch": "feat" }));
    assert!(refused.contains("none was had in"), "{refused}");

    let session = "3f2b8c1e-0d4a-4c7e-9b1f-6a5d2e8c7b40";
    world.session_by_hand(&main, session, "rename two");
    // Named nowhere: the sessions had in the main checkout, to pick from.
    let out = world.try_nit(&["worker", "attach", "--from-session", "app", "feat"]);
    let refused = out.unwrap_err();
    assert!(refused.contains("give the `session`"), "{refused}");
    assert!(refused.contains(session), "{refused}");
    assert!(refused.contains("rename two"), "{refused}");

    let refused = move_in(json!({
        "repo": "app", "branch": "feat", "session": "9a1c2b3d-4e5f-4a6b-8c7d-0e1f2a3b4c5d",
    }));
    assert!(
        refused.contains("there is no Claude Code session"),
        "{refused}"
    );

    let mut own = world.program_in("claude", &main);
    let refused = move_in(json!({ "repo": "app", "branch": "feat", "session": session }));
    own.kill().unwrap();
    own.wait().unwrap();
    assert!(refused.contains("claude (pid"), "{refused}");
    assert!(refused.contains("where session"), "{refused}");
    let listed = world.rpc("worktree_ls", json!({}));
    assert_eq!(listed["worktrees"], json!([]), "{listed}");

    // One running below the main checkout (in src/, as in a worktree of
    // nit's) is not where it was had.
    let mut below = world.program_in("claude", &main.join("src"));
    let moved = world.try_rpc(
        "worker_move_in",
        json!({ "repo": "app", "branch": "feat", "session": session }),
    );
    below.kill().unwrap();
    below.wait().unwrap();
    let moved = moved.unwrap();
    assert_eq!(moved["session"]["id"], session, "{moved}");
}
