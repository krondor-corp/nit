//! Repos the config declares by origin and path: cloned, registered,
//! refused or forgotten by the daemon, with no command.

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use common::{git, Server};
use nit_server::repos::Reconciler;
use nit_server::runtime::Service;

/// The harness every test server has, so a config that declares repos
/// still has its agent.
fn harness(server: &Server) -> String {
    let bin = server.dir.path().canonicalize().unwrap().join("agent");
    format!(
        "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{}\"\nconfig_dir = \"{}\"\n",
        bin.display(),
        server.claude_dir()
    )
}

/// `harness`, and `[repos.<name>]` declaring `origin` at `path`.
fn declaring(server: &Server, repos: &[(&str, &str, &Path)]) -> String {
    let mut text = harness(server);
    for (name, origin, path) in repos {
        text.push_str(&format!(
            "[repos.{name}]\norigin = \"{origin}\"\npath = \"{}\"\n",
            path.display()
        ));
    }
    text
}

/// A repo to clone from: `git_repo`, as a `file://` origin.
fn remote(server: &Server, name: &str) -> String {
    format!("file://{}", server.git_repo(name))
}

/// Write the config as the account would by hand, and reconcile it as
/// the daemon does when it starts.
async fn start_with(server: &Server, text: &str) {
    fs::write(server.state.paths.config_file(), text).unwrap();
    let config = server.state.config().await.unwrap();
    server
        .state
        .declared
        .reconcile(&config, &server.state.db)
        .await;
}

async fn listed(server: &Server) -> Value {
    server.ok("repo_ls", json!({})).await
}

#[tokio::test]
async fn a_repo_declared_where_nothing_is_is_cloned_and_listed_with_no_other_command() {
    let server = Server::new().await;
    let origin = remote(&server, "upstream");
    let path = server.dir.path().canonicalize().unwrap().join("code/app");
    start_with(&server, &declaring(&server, &[("app", &origin, &path)])).await;

    assert!(path.join("README.md").exists());
    let ls = listed(&server).await;
    assert_eq!(ls["repos"][0]["name"], "app");
    assert_eq!(ls["repos"][0]["path"], path.display().to_string());
    assert_eq!(ls["repos"][0]["origin"], origin);
    assert_eq!(ls["declared"], json!([]));

    // Work can be spawned in it at once.
    server
        .ok(
            "worktree_create",
            json!({ "repo": "app", "branch": "feat/x" }),
        )
        .await;
    assert_eq!(server.settled("app", "feat/x").await["state"], "ready");

    // Two entries of one origin are two clones, two repos.
    let again = server
        .dir
        .path()
        .canonicalize()
        .unwrap()
        .join("code/app-two");
    start_with(
        &server,
        &declaring(
            &server,
            &[("app", &origin, &path), ("app-two", &origin, &again)],
        ),
    )
    .await;
    let ls = listed(&server).await;
    let names: Vec<&str> = ls["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["app", "app-two"]);
}

#[tokio::test]
async fn a_path_holding_another_repo_is_reported_and_left_untouched() {
    let server = Server::new().await;
    let origin = remote(&server, "upstream");
    let other = server.git_repo("other");
    git(
        Path::new(&other),
        &["remote", "add", "origin", "https://example.com/x/other"],
    );
    let plain = server.dir.path().canonicalize().unwrap().join("plain");
    fs::create_dir(&plain).unwrap();
    fs::write(plain.join("notes.txt"), "mine\n").unwrap();
    let before = fs::read_dir(&other).unwrap().count();

    start_with(
        &server,
        &declaring(
            &server,
            &[
                ("app", &origin, Path::new(&other)),
                ("notes", &origin, &plain),
            ],
        ),
    )
    .await;

    let ls = listed(&server).await;
    assert_eq!(ls["repos"], json!([]));
    let app = &ls["declared"][0];
    assert_eq!(app["name"], "app");
    assert_eq!(app["state"], "refused");
    let why = app["why"].as_str().unwrap();
    assert!(
        why.contains("is a checkout of https://example.com/x/other"),
        "{why}"
    );
    let notes = &ls["declared"][1];
    assert_eq!(notes["state"], "refused");
    assert!(
        notes["why"]
            .as_str()
            .unwrap()
            .contains("not a git checkout"),
        "{notes}"
    );

    assert_eq!(fs::read_dir(&other).unwrap().count(), before);
    assert_eq!(
        fs::read_to_string(plain.join("notes.txt")).unwrap(),
        "mine\n"
    );
    assert_eq!(fs::read_dir(&plain).unwrap().count(), 1);
}

#[tokio::test]
async fn an_entry_taken_out_is_forgotten_but_not_while_nit_tracks_work_in_it() {
    let server = Server::new().await;
    let origin = remote(&server, "upstream");
    let path = server.dir.path().canonicalize().unwrap().join("app");
    let declared = declaring(&server, &[("app", &origin, &path)]);
    start_with(&server, &declared).await;

    // Only the config forgets it.
    let rm = server.refused("repo_rm", json!({ "name": "app" })).await;
    assert!(rm.contains("declared in the config"), "{rm}");

    server
        .ok(
            "worktree_create",
            json!({ "repo": "app", "branch": "feat/x" }),
        )
        .await;
    server.settled("app", "feat/x").await;
    start_with(&server, &harness(&server)).await;
    let ls = listed(&server).await;
    assert_eq!(ls["repos"][0]["name"], "app", "{ls}");
    let trouble = ls["repos"][0]["trouble"].as_str().unwrap();
    assert!(trouble.contains("out of the config, but kept"), "{trouble}");
    assert!(trouble.contains("1 worktree"), "{trouble}");

    server
        .ok("worktree_rm", json!({ "repo": "app", "branch": "feat/x" }))
        .await;
    start_with(&server, &harness(&server)).await;
    assert_eq!(listed(&server).await["repos"], json!([]));
    // Nothing on disk is deleted.
    assert!(path.join("README.md").exists());
}

#[tokio::test]
async fn repos_added_by_command_and_their_settings_work_as_before() {
    let server = Server::new().await;
    let path = server.git_repo("app");
    server
        .ok("repo_add", json!({ "name": "app", "path": path }))
        .await;
    // A section with no origin and path is that repo's settings.
    let text = format!("{}[repos.app]\nbase = \"main\"\n", harness(&server));
    server.ok("config_set", json!({ "toml": text })).await;
    start_with(&server, &text).await;
    let ls = listed(&server).await;
    assert_eq!(ls["repos"][0]["name"], "app");
    assert!(ls["repos"][0].get("origin").is_none(), "{ls}");
    assert_eq!(ls["declared"], json!([]));
    server.ok("repo_rm", json!({ "name": "app" })).await;
    server
        .ok("repo_add", json!({ "name": "app", "path": path }))
        .await;

    // Declared with another path, it is a mistake naming both.
    let elsewhere = server.dir.path().canonicalize().unwrap().join("elsewhere");
    let origin = remote(&server, "upstream");
    let text = declaring(&server, &[("app", &origin, &elsewhere)]);
    let refused = server.refused("config_set", json!({ "toml": text })).await;
    assert!(
        refused.contains(&elsewhere.display().to_string()),
        "{refused}"
    );
    assert!(refused.contains(&path), "{refused}");
    // Written by hand, it is reported the same, and nothing is cloned.
    start_with(&server, &text).await;
    let trouble = listed(&server).await["repos"][0]["trouble"].clone();
    assert!(trouble.as_str().unwrap().contains(&path), "{trouble}");
    assert!(!elsewhere.exists());

    // Declared where it is, it is declared from now on.
    let text = declaring(
        &server,
        &[("app", "https://example.com/x/app", Path::new(&path))],
    );
    start_with(&server, &text).await;
    let ls = listed(&server).await;
    assert!(ls["repos"][0].get("trouble").is_none(), "{ls}");
    let rm = server.refused("repo_rm", json!({ "name": "app" })).await;
    assert!(rm.contains("declared in the config"), "{rm}");
}

#[tokio::test]
async fn the_daemon_reconciles_when_it_starts_and_when_the_config_is_set() {
    let server = Server::new().await;
    let origin = remote(&server, "upstream");
    let path = server.dir.path().canonicalize().unwrap().join("app");
    let (_stop, stopped) = tokio::sync::watch::channel(());
    tokio::spawn(Reconciler::run(server.state.clone(), stopped));

    let text = declaring(&server, &[("app", &origin, &path)]);
    server.ok("config_set", json!({ "toml": text })).await;
    for _ in 0..200 {
        if listed(&server).await["repos"][0]["name"] == "app" {
            assert!(path.join("README.md").exists());
            return;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("never cloned: {}", listed(&server).await);
}
