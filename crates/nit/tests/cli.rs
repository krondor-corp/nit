//! The command line run as a person runs it: the binary, against a
//! sandbox of its own.

mod common;

use common::Sandbox;
use nit_cli::context::{AppCtx, Ctx, Flags};
use nit_core::VERSION;

#[test]
fn the_version_needs_nothing_at_all() {
    let sandbox = Sandbox::new();
    // As a command and as a flag: the version, and the build it is.
    for asked in ["version", "--version"] {
        let out = sandbox.nit().arg(asked).assert().success();
        let text = String::from_utf8(out.get_output().stdout.clone()).unwrap();
        assert_eq!(text.trim(), format!("nit {VERSION}"), "{asked}");
    }
    assert!(VERSION.starts_with(env!("CARGO_PKG_VERSION")) && VERSION.ends_with(')'));
}

#[test]
fn asking_after_the_daemon_does_not_start_one() {
    let sandbox = Sandbox::new();
    let out = sandbox
        .nit()
        .args(["daemon", "status"])
        .env_remove("NIT_NO_AUTOSTART")
        .assert()
        .success();
    let text = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(text.starts_with("not running"), "{text}");
    assert!(!sandbox.paths().socket().exists());
}

#[test]
fn a_command_that_needs_the_daemon_says_how_to_start_it_when_it_may_not() {
    let sandbox = Sandbox::new();
    let out = sandbox.nit().args(["wt", "ls"]).assert().failure();
    let text = String::from_utf8(out.get_output().stderr.clone()).unwrap();
    assert!(text.contains("nit daemon start"), "{text}");
}

#[test]
fn a_hook_outside_a_worker_does_nothing_and_succeeds() {
    let sandbox = Sandbox::new();
    sandbox
        .nit()
        .args(["hook", "idle"])
        .env_remove("NIT_WORKER")
        .assert()
        .success()
        .stdout("");
}

#[test]
fn json_is_what_a_result_prints_as_when_asked() {
    let sandbox = Sandbox::new();
    let out = sandbox
        .nit()
        .args(["--json", "daemon", "status"])
        .assert()
        .success();
    let text = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let report: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(report["running"], false);
}

#[test]
fn the_mcp_bridge_answers_each_message_on_its_own_line_and_notifications_not_at_all() {
    let sandbox = Sandbox::new();
    let messages = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
        "not json",
    ];
    let out = sandbox
        .nit()
        .args(["mcp", "serve"])
        // The bridge starts the daemon, as one in a session would.
        .env_remove("NIT_NO_AUTOSTART")
        .write_stdin(messages.join("\n") + "\n")
        .assert()
        .success();
    sandbox.nit().args(["daemon", "stop"]).assert().success();

    let text = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let answers: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(answers.len(), 3, "{text}");
    assert_eq!(answers[0]["result"]["serverInfo"]["name"], "nit");
    assert!(answers[1]["result"]["tools"].as_array().unwrap().len() > 1);
    assert_eq!(answers[2]["error"]["code"], -32700);
}

#[test]
fn a_context_built_in_process_points_at_the_sandbox() {
    let sandbox = Sandbox::new();
    let app = AppCtx::load(sandbox.paths(), Flags::default());
    let ctx = Ctx::as_is(app);
    assert!(ctx.paths.socket().starts_with(sandbox.paths().data_dir()));
}
