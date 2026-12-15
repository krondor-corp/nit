//! Projects: where issues are in Linear, apart from where the checkout
//! is. Filed for without the checkout, two to one repo, and a profile's
//! rules for those that name none.

mod common;

use std::fs;

use serde_json::{json, Value};

use common::{filed_in_linear, linear, linear_issue, Server, LINEAR_KEY};
use nit_server::pickup::Survey;

/// An unstarted issue with these labels, in this Linear project.
fn issue(identifier: &str, labels: &[&str], project: &str) -> Value {
    let mut issue = linear_issue(identifier, &format!("Do {identifier}"), "");
    let labels: Vec<Value> = labels.iter().map(|l| json!({ "name": l })).collect();
    issue["labels"] = json!({ "nodes": labels });
    issue["project"] = json!({ "name": project });
    issue["inverseRelations"] = json!({ "nodes": [] });
    issue
}

const RULES: &str = "\
[rules.bot]\nagent = \"claude\"\nlabels = [\"bot\"]\n\
[rules.hard]\nagent = \"claude\"\nlabels = [\"hard\"]\n";

/// A server whose Linear holds `issues`, with the repo `app` registered
/// and this config, after its harness. Its job workers are not started:
/// the only pickup that runs is the test's own, never one a filing
/// queued.
async fn with(issues: Vec<Value>, config: &str) -> Server {
    let url = linear(json!(issues), json!([])).await;
    let server = Server::with_linear_key_idle(&url, Some(LINEAR_KEY)).await;
    let path = server.git_repo("app");
    server.register("app", &path).await;
    let bin = server.harness("agent", "9.9.9");
    let settings = server.claude_dir();
    let profile = server.profile("KRO");
    server.agents(&format!(
        "{profile}[harnesses.claude]\nprovider = \"claude-code\"\nbin = \"{bin}\"\n\
         config_dir = \"{settings}\"\n{RULES}{config}"
    ));
    server
}

/// What pickup would do with each of `project`'s issues, as `id: what`.
fn decisions(listed: &Value, project: &str) -> Vec<String> {
    let projects = listed["projects"].as_array().unwrap();
    let found = projects.iter().find(|p| p["project"] == project).unwrap();
    found["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            let what = match i["decision"].as_str().unwrap() {
                "take" => format!("rule {}", i["rule"].as_str().unwrap()),
                other => other.to_string(),
            };
            format!("{}: {what}", i["identifier"].as_str().unwrap())
        })
        .collect()
}

#[tokio::test]
async fn an_issue_is_filed_for_a_project_whose_repo_is_not_on_this_machine() {
    let server = with(
        vec![issue("KRO-1", &["bot"], "web")],
        "[projects.plans]\nteam = \"KRO\"\nlinear_project = \"app\"\npickup = [\"bot\"]\n\
         [projects.far]\nteam = \"KRO\"\nlinear_project = \"web\"\nrepo = \"far\"\n\
         pickup = [\"bot\"]\n",
    )
    .await;

    let filed = server
        .ok(
            "issue_new",
            json!({ "project": "plans", "title": "Plan it", "rule": "bot" }),
        )
        .await;
    let id = filed["identifier"].as_str().unwrap();
    let asked = filed_in_linear(&server.state.environment.linear_url, id).await;
    assert_eq!(asked["projectId"], "project-app");
    assert_eq!(asked["teamId"], "team-kro");

    // Pickup passes over both, saying why: not a failure.
    let listed = server.ok("pickup_ls", json!({})).await;
    for (project, why) in [
        ("plans", "names no repo"),
        ("far", "`far` is not on this machine"),
    ] {
        let found = listed["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["project"] == project)
            .unwrap();
        assert!(found["away"].as_str().unwrap().contains(why), "{found}");
        assert!(found["error"].is_null(), "{found}");
        assert_eq!(found["issues"], json!([]), "{found}");
    }
    let acted = Survey::pick_up(&server.state).await.unwrap();
    assert!(acted.started.is_empty() && acted.failed.is_empty());

    // Its issues are still there to be read.
    let board = server.ok("repo_issues", json!({ "project": "far" })).await;
    assert!(board["away"].as_str().unwrap().contains("far"), "{board}");
    assert_eq!(board["issues"][0]["identifier"], "KRO-1");
}

const TWO_ON_APP: &str = "\
[projects.app]\nteam = \"KRO\"\nlinear_project = \"app\"\nrepo = \"app\"\npickup = [\"hard\"]\n\
[projects.web]\nteam = \"KRO\"\nlinear_project = \"web\"\nrepo = \"app\"\npickup = [\"bot\"]\n";

#[tokio::test]
async fn two_projects_feed_one_repo_each_with_its_own_rules() {
    let server = with(
        vec![
            issue("KRO-1", &["bot"], "app"),
            issue("KRO-2", &["bot"], "web"),
            issue("KRO-3", &["hard"], "web"),
            issue("KRO-4", &["hard"], "app"),
        ],
        TWO_ON_APP,
    )
    .await;

    let listed = server.ok("pickup_ls", json!({})).await;
    assert_eq!(
        decisions(&listed, "app"),
        ["KRO-1: no_rule", "KRO-4: rule hard"]
    );
    assert_eq!(
        decisions(&listed, "web"),
        ["KRO-2: rule bot", "KRO-3: no_rule"]
    );

    // Naming the repo alone can't say which.
    for (method, params) in [
        ("repo_issues", json!({ "repo": "app" })),
        ("issue_new", json!({ "repo": "app", "title": "Which?" })),
    ] {
        let reply = server.call(method, params).await;
        let error = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(
            error.contains("`app`, `web`): name one"),
            "{method}: {reply}"
        );
    }

    // Naming the project files it there, for that project's rule.
    let filed = server
        .ok(
            "issue_new",
            json!({ "project": "web", "title": "Web work", "rule": "bot" }),
        )
        .await;
    assert_eq!(filed["rule"], "bot");
    let id = filed["identifier"].as_str().unwrap();
    let asked = filed_in_linear(&server.state.environment.linear_url, id).await;
    assert_eq!(asked["projectId"], "project-web");
    let reply = server
        .call(
            "issue_new",
            json!({ "project": "app", "title": "Not here", "rule": "bot" }),
        )
        .await;
    let error = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(error.contains("has no pickup rule `bot`"), "{reply}");

    // Pickup starts each in the one repo. Filing for a rule queued a
    // pickup of its own, which may have started some of them first.
    let acted = Survey::pick_up(&server.state).await.unwrap();
    assert!(acted.failed.is_empty(), "{:?}", acted.failed);
    let listed = server.ok("worktree_ls", json!({ "repo": "app" })).await;
    let mut picked: Vec<&str> = listed["worktrees"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["picked_up"] == true)
        .map(|w| w["issue"].as_str().unwrap())
        .collect();
    picked.sort();
    assert_eq!(picked, [id, "KRO-2", "KRO-4"], "{listed}");
}

#[tokio::test]
async fn a_profile_wide_pickup_applies_to_a_project_that_sets_none() {
    let url = linear(
        json!([
            issue("KRO-1", &["bot"], "app"),
            issue("KRO-2", &["hard"], "app")
        ]),
        json!([]),
    )
    .await;
    let server = Server::with_linear_key(&url, None).await;
    let path = server.git_repo("app");
    server.register("app", &path).await;
    let key = server.dir.path().join("linear-key");
    fs::write(&key, format!("{LINEAR_KEY}\n")).unwrap();
    let bin = server.harness("agent", "9.9.9");
    let settings = server.claude_dir();
    server.agents(&format!(
        "[harnesses.claude]\nprovider = \"claude-code\"\nbin = \"{bin}\"\n\
         config_dir = \"{settings}\"\n{RULES}\
         [profiles.krondor]\nkey_file = \"{key}\"\nteam = \"KRO\"\npickup = [\"hard\", \"bot\"]\n\
         [projects.app]\nlinear_project = \"app\"\nrepo = \"app\"\n\
         [projects.web]\nlinear_project = \"app\"\npickup = []\n",
        key = key.display()
    ));

    let listed = server.ok("pickup_ls", json!({})).await;
    assert_eq!(
        decisions(&listed, "app"),
        ["KRO-1: rule bot", "KRO-2: rule hard"]
    );
    // One that lists none of its own has none: nothing to look at.
    let names: Vec<&str> = listed["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["project"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["app"]);
    let board = server.ok("repo_issues", json!({ "repo": "app" })).await;
    let rules: Vec<&str> = board["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["rule"].as_str().unwrap())
        .collect();
    assert_eq!(rules, ["hard", "bot"]);
}
