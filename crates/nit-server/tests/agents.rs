//! Harnesses, agents and hooks through the real router: what a worker can
//! run on this machine, changing it, and nit's hooks in a harness's
//! settings. Every settings file here is under the test's own directory.

mod common;

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use common::Server;

fn harness<'a>(listed: &'a Value, name: &str) -> &'a Value {
    listed["harnesses"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["name"] == name)
        .unwrap()
}

#[tokio::test]
async fn the_harnesses_and_agents_on_the_machine_are_listed_with_what_is_wrong() {
    let server = Server::new().await;
    let listed = server.local("agent_ls", json!({})).await["result"].clone();
    let standin = harness(&listed, "agent");
    assert_eq!(standin["provider"], "claude-code");
    assert_eq!(standin["version"], "9.9.9");
    assert_eq!(standin["hooks"], "missing");
    assert!(standin.get("problem").is_none(), "{standin}");
    assert_eq!(listed["agents"][0]["name"], "agent");
    assert_eq!(listed["agents"][0]["default"], true);

    // One that isn't installed says so, and is still listed.
    let old = server.harness("old", "1.0.0");
    let dir = server.claude_dir();
    server.agents(&format!(
        "default = \"old\"\n\
         [harnesses.old]\nprovider = \"claude-code\"\nbin = \"{old}\"\nconfig_dir = \"{dir}\"\n\
         [harnesses.gone]\nprovider = \"claude-code\"\nbin = \"/no/such\"\nconfig_dir = \"{dir}\"\n"
    ));
    let listed = server.local("agent_ls", json!({})).await["result"].clone();
    let problem = harness(&listed, "old")["problem"].as_str().unwrap();
    assert!(problem.contains("needs 2.0.0 or newer"), "{problem}");
    let problem = harness(&listed, "gone")["problem"].as_str().unwrap();
    assert!(problem.contains("could not run"), "{problem}");
}

#[tokio::test]
async fn the_config_is_read_changed_and_a_mistake_or_a_stale_edit_is_refused() {
    let server = Server::new().await;
    let read = server.local("agent_config", json!({})).await["result"].clone();
    let text = read["toml"].as_str().unwrap();
    assert!(text.contains("[harnesses.agent]"), "{text}");

    let changed = format!("{text}\n[agents.fast]\nharness = \"agent\"\nmodel = \"haiku\"\n");
    let saved = server
        .local(
            "agent_configure",
            json!({ "toml": changed, "expect_revision": read["revision"] }),
        )
        .await;
    let names: Vec<&str> = saved["result"]["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["fast"]);

    // The same edit again was made against text that is no longer there.
    let stale = server
        .local(
            "agent_configure",
            json!({ "toml": changed, "expect_revision": read["revision"] }),
        )
        .await;
    let message = stale["error"]["message"].as_str().unwrap();
    assert!(message.contains("changed since it was read"), "{message}");

    // A mistake is refused and the file is as it was.
    let before = fs::read_to_string(&server.state.place.agents_file).unwrap();
    let broken = server
        .local(
            "agent_configure",
            json!({ "toml": "[agents.x]\nharnes = 1\n" }),
        )
        .await;
    let message = broken["error"]["message"].as_str().unwrap();
    assert!(message.contains("unknown field"), "{message}");
    let after = fs::read_to_string(&server.state.place.agents_file).unwrap();
    assert_eq!(before, after);
}

#[tokio::test]
async fn with_no_file_the_config_is_a_starting_point_that_reads() {
    let server = Server::new().await;
    fs::remove_file(&server.state.place.agents_file).unwrap();
    let read = server.local("agent_config", json!({})).await["result"].clone();
    let text = read["toml"].as_str().unwrap();
    assert!(text.contains("# The harnesses and agents"), "{text}");
    assert!(!server.state.place.agents_file.exists());
}

#[tokio::test]
async fn hooks_are_put_in_a_harness_s_settings_and_taken_out_again() {
    let server = Server::new().await;
    let settings = Path::new(&server.claude_dir()).join("settings.json");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(&settings, r#"{ "model": "opus" }"#).unwrap();

    let dry = server
        .local("agent_hooks", json!({ "action": "setup", "dry_run": true }))
        .await["result"]
        .clone();
    assert_eq!(dry["files"][0]["hooks"], "missing");
    assert_eq!(dry["files"][0]["changed"], true);
    assert_eq!(
        fs::read_to_string(&settings).unwrap(),
        r#"{ "model": "opus" }"#
    );

    let set = server
        .local("agent_hooks", json!({ "action": "setup" }))
        .await["result"]
        .clone();
    assert_eq!(set["files"][0]["harnesses"], json!(["agent"]));
    assert_eq!(set["files"][0]["hooks"], "current");
    let written: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(written["model"], "opus");
    assert!(written["hooks"]["Stop"].is_array());

    let status = server
        .local("agent_hooks", json!({ "action": "status" }))
        .await;
    assert_eq!(status["result"]["files"][0]["hooks"], "current");
    assert_eq!(status["result"]["files"][0]["changed"], false);

    server
        .local("agent_hooks", json!({ "action": "remove" }))
        .await;
    let written: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(written, json!({ "model": "opus" }));
}

#[tokio::test]
async fn a_key_holder_can_look_but_not_change_the_machine_s_agents() {
    let server = Server::new().await;
    let key = server.key("laptop").await;
    server.ok(&key, "agent_ls", json!({})).await;
    server
        .ok(&key, "agent_hooks", json!({ "action": "status" }))
        .await;
    for (method, params) in [
        ("agent_config", json!({})),
        ("agent_configure", json!({ "toml": "" })),
        ("agent_hooks", json!({ "action": "setup" })),
    ] {
        let refused = server.refused(&key, method, params).await;
        assert!(refused.contains("only the account"), "{method}: {refused}");
    }
}
