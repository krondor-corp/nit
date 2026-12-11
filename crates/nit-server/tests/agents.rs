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
    let listed = server.call("agent_ls", json!({})).await["result"].clone();
    let standin = harness(&listed, "agent");
    assert_eq!(standin["provider"], "claude-code");
    assert_eq!(standin["version"], "9.9.9");
    // The test's server installs nit's hooks, as setup would; its MCP
    // server is not installed.
    assert_eq!(standin["hooks"], "current");
    assert_eq!(standin["mcp"], "missing");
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
    let listed = server.call("agent_ls", json!({})).await["result"].clone();
    let problem = harness(&listed, "old")["problem"].as_str().unwrap();
    assert!(problem.contains("needs 2.0.0 or newer"), "{problem}");
    let problem = harness(&listed, "gone")["problem"].as_str().unwrap();
    assert!(problem.contains("could not run"), "{problem}");
}

#[tokio::test]
async fn the_config_is_read_changed_and_a_mistake_or_a_stale_edit_is_refused() {
    let server = Server::new().await;
    let read = server.call("config_get", json!({})).await["result"].clone();
    let text = read["toml"].as_str().unwrap();
    assert!(text.contains("[harnesses.agent]"), "{text}");

    let changed = format!("{text}\n[agents.fast]\nharness = \"agent\"\nmodel = \"haiku\"\n");
    let saved = server
        .call(
            "config_set",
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
        .call(
            "config_set",
            json!({ "toml": changed, "expect_revision": read["revision"] }),
        )
        .await;
    let message = stale["error"]["message"].as_str().unwrap();
    assert!(message.contains("changed since it was read"), "{message}");

    // A mistake is refused and the file is as it was.
    let before = fs::read_to_string(server.state.paths.config_file()).unwrap();
    let broken = server
        .call("config_set", json!({ "toml": "[agents.x]\nharnes = 1\n" }))
        .await;
    let message = broken["error"]["message"].as_str().unwrap();
    assert!(message.contains("unknown field"), "{message}");
    let after = fs::read_to_string(server.state.paths.config_file()).unwrap();
    assert_eq!(before, after);
}

#[tokio::test]
async fn with_no_file_the_config_is_a_starting_point_that_reads() {
    let server = Server::new().await;
    fs::remove_file(server.state.paths.config_file()).unwrap();
    let read = server.call("config_get", json!({})).await["result"].clone();
    let text = read["toml"].as_str().unwrap();
    assert!(text.contains("# nit's config for this user"), "{text}");
    assert!(!server.state.paths.config_file().exists());
}

#[tokio::test]
async fn hooks_and_the_mcp_server_are_put_in_a_harness_s_config_and_taken_out_again() {
    let server = Server::new().await;
    let settings = Path::new(&server.claude_dir()).join("settings.json");
    let servers = Path::new(&server.claude_dir()).join(".claude.json");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(&settings, r#"{ "model": "opus" }"#).unwrap();

    let dry = server
        .call("agent_hooks", json!({ "action": "setup", "dry_run": true }))
        .await["result"]
        .clone();
    assert_eq!(dry["files"][0]["hooks"], "missing");
    assert_eq!(dry["files"][0]["mcp"], "missing");
    assert_eq!(dry["files"][0]["changed"], true);
    assert!(!servers.exists());
    assert_eq!(
        fs::read_to_string(&settings).unwrap(),
        r#"{ "model": "opus" }"#
    );

    let set = server
        .call("agent_hooks", json!({ "action": "setup" }))
        .await["result"]
        .clone();
    assert_eq!(set["files"][0]["harnesses"], json!(["agent"]));
    assert_eq!(set["files"][0]["hooks"], "current");
    let written: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(written["model"], "opus");
    assert!(written["hooks"]["Stop"].is_array());
    // The harness installed nit's server itself, bound to this non-default
    // daemon's paths.
    assert_eq!(set["files"][0]["mcp"], "current");
    let listed: Value = serde_json::from_str(&fs::read_to_string(&servers).unwrap()).unwrap();
    assert_eq!(
        listed["mcpServers"]["nit"],
        json!({
            "type": "stdio",
            "command": "nit",
            "args": ["mcp", "serve"],
            "env": server.state.paths.env(),
        })
    );

    let status = server
        .call("agent_hooks", json!({ "action": "status" }))
        .await;
    assert_eq!(status["result"]["files"][0]["hooks"], "current");
    assert_eq!(status["result"]["files"][0]["mcp"], "current");
    assert_eq!(status["result"]["files"][0]["changed"], false);

    server
        .call("agent_hooks", json!({ "action": "remove" }))
        .await;
    let written: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(written, json!({ "model": "opus" }));
    assert!(!servers.exists());
}

#[tokio::test]
async fn a_non_default_daemon_reports_a_bare_or_other_daemon_mcp_entry_as_outdated_and_replaces_it()
{
    let server = Server::new().await;
    let servers = Path::new(&server.claude_dir()).join(".claude.json");
    fs::create_dir_all(servers.parent().unwrap()).unwrap();

    // A bare entry (as a default daemon writes) is reported as outdated.
    fs::write(
        &servers,
        json!({
            "mcpServers": {
                "nit": { "type": "stdio", "command": "nit", "args": ["mcp", "serve"] }
            }
        })
        .to_string(),
    )
    .unwrap();
    let listed = server.call("agent_ls", json!({})).await["result"].clone();
    assert_eq!(harness(&listed, "agent")["mcp"], "outdated");

    // Setup replaces it with one bound to this daemon.
    let set = server
        .call("agent_hooks", json!({ "action": "setup" }))
        .await["result"]
        .clone();
    assert_eq!(set["files"][0]["changed"], true);
    assert_eq!(set["files"][0]["mcp"], "current");
    let listed = server.call("agent_ls", json!({})).await["result"].clone();
    assert_eq!(harness(&listed, "agent")["mcp"], "current");

    // An entry bound to another daemon is also outdated, and setup takes it over.
    fs::write(
        &servers,
        json!({
            "mcpServers": {
                "nit": {
                    "type": "stdio",
                    "command": "nit",
                    "args": ["mcp", "serve"],
                    "env": { "NIT_SOCKET": "/some/other/nit.sock" },
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    let listed = server.call("agent_ls", json!({})).await["result"].clone();
    assert_eq!(harness(&listed, "agent")["mcp"], "outdated");
    let set = server
        .call("agent_hooks", json!({ "action": "setup" }))
        .await["result"]
        .clone();
    assert_eq!(set["files"][0]["changed"], true);
    assert_eq!(set["files"][0]["mcp"], "current");
}
