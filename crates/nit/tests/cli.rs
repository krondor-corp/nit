//! The command line run as a person runs it: the binary, against a
//! sandbox of its own.

mod common;

use common::Sandbox;
use nit_cli::context::{AppCtx, Ctx, Flags};

#[test]
fn the_version_needs_nothing_at_all() {
    let sandbox = Sandbox::new();
    let out = sandbox.nit().arg("version").assert().success();
    let text = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert_eq!(text.trim(), format!("nit {}", env!("CARGO_PKG_VERSION")));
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
fn a_context_built_in_process_points_at_the_sandbox() {
    let sandbox = Sandbox::new();
    let app = AppCtx::load(sandbox.paths(), Flags::default());
    let ctx = Ctx::as_is(app);
    assert!(ctx.paths.socket().starts_with(sandbox.paths().data_dir()));
}
