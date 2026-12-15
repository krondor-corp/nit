//! Pickup through the real router, against a stand-in Linear: what the
//! rules would do with each issue, and what a run does.

mod common;

use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use common::{filed_in_linear, linear, linear_issue, Server, LINEAR_KEY};
use nit_server::pickup::Survey;

/// An unstarted issue with these labels, this far down the board.
fn issue(identifier: &str, labels: &[&str], order: f64) -> Value {
    let mut issue = linear_issue(identifier, &format!("Do {identifier}"), "");
    let labels: Vec<Value> = labels.iter().map(|l| json!({ "name": l })).collect();
    issue["labels"] = json!({ "nodes": labels });
    issue["sortOrder"] = json!(order);
    issue["inverseRelations"] = json!({ "nodes": [] });
    issue
}

/// A server connected to a Linear holding `issues`, with a repo `app`,
/// two agents (`opus` and `sonnet`, both the stand-in harness), and a
/// project `app` worked in it, followed by `rules`: its `pickup`, and the
/// rules it names.
async fn with_rules(issues: Vec<Value>, max_workers: u32, rules: &str) -> Server {
    with_rules_and_key(issues, max_workers, rules, Some(LINEAR_KEY)).await
}

async fn with_rules_and_key(
    issues: Vec<Value>,
    max_workers: u32,
    rules: &str,
    key: Option<&str>,
) -> Server {
    let url = linear(json!(issues), json!([])).await;
    with_rules_at(&url, max_workers, rules, key).await
}

/// A server whose Linear is the stand-in at `url`. With no key, its
/// profile's key file is not there.
async fn with_rules_at(url: &str, max_workers: u32, rules: &str, key: Option<&str>) -> Server {
    configured(
        Server::with_linear_key(url, key).await,
        max_workers,
        rules,
        key,
    )
    .await
}

/// [`with_rules`], with no job workers: the only pickup that runs is the
/// test's own, never one a filing queued.
async fn idle_with_rules(issues: Vec<Value>, max_workers: u32, rules: &str) -> Server {
    let url = linear(json!(issues), json!([])).await;
    let server = Server::with_linear_key_idle(&url, Some(LINEAR_KEY)).await;
    configured(server, max_workers, rules, Some(LINEAR_KEY)).await
}

/// `server`, with the repo `app`, two agents, and `rules` for `app`.
async fn configured(server: Server, max_workers: u32, rules: &str, key: Option<&str>) -> Server {
    let profile = match key {
        Some(_) => server.profile("KRO"),
        None => format!(
            "[profiles.linear]\nkey_file = \"{}\"\nteam = \"KRO\"\n",
            server.dir.path().join("no-such-key").display()
        ),
    };
    let path = server.git_repo("app");
    server.register("app", &path).await;
    let bin = server.harness("agent", "9.9.9");
    let settings = server.claude_dir();
    server.agents(&format!(
        "max_workers = {max_workers}\ndefault = \"sonnet\"\n{profile}\
         [harnesses.h]\nprovider = \"claude-code\"\nbin = \"{bin}\"\nconfig_dir = \"{settings}\"\n\
         [agents.opus]\nharness = \"h\"\nmodel = \"opus\"\n\
         [agents.sonnet]\nharness = \"h\"\nmodel = \"sonnet\"\n\
         [projects.app]\nrepo = \"app\"\nlinear_project = \"app\"\n{rules}"
    ));
    server
}

const TWO_RULES: &str = "\
pickup = [\"hard\", \"bot\"]\n\
[rules.hard]\nagent = \"opus\"\nlabels = [\"hard\"]\n\
[rules.bot]\nagent = \"sonnet\"\nlabels = [\"bot\"]\nnot_labels = [\"needs-design\"]\n";

/// The issue once its move to started has landed: that is a job, and
/// runs after the pickup that queued it.
async fn started_in_linear(server: &Server, id: &str) -> Value {
    for _ in 0..200 {
        let issue = server.ok("issue_get", json!({ "issue": id })).await;
        if issue["state"] == "started" {
            return issue;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("{id} was never moved to started");
}

/// One look for issues to pick up, as the `PickUp` job makes it.
async fn pick_up(server: &Server) -> Value {
    let acted = Survey::pick_up(&server.state).await.unwrap();
    let ids = |ids: &[_]| ids.iter().map(ToString::to_string).collect::<Vec<_>>();
    json!({
        "started": acted.started.iter().map(|s| json!({
            "issue": s.issue.to_string(),
            "agent": s.agent.to_string(),
            "branch": s.branch,
        })).collect::<Vec<_>>(),
        "waiting": ids(&acted.waiting),
        "failed": acted.failed,
    })
}

/// What pickup would do with each of a repo's issues.
fn decisions(repo: &Value) -> Vec<(String, String)> {
    repo["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            let id = i["identifier"].as_str().unwrap().to_string();
            let what = match i["decision"].as_str().unwrap() {
                "take" => format!(
                    "rule {} {}",
                    i["rule"].as_str().unwrap(),
                    i["agent"].as_str().unwrap()
                ),
                other => other.to_string(),
            };
            (id, what)
        })
        .collect()
}

#[tokio::test]
async fn each_issue_goes_to_the_first_rule_that_matches_it_in_board_order() {
    let mut blocked = issue("KRO-5", &["bot"], 0.5);
    blocked["inverseRelations"] = json!({ "nodes": [
        { "id": "rel-9-5", "type": "blocks", "issue": { "identifier": "KRO-9", "state": { "id": "state-todo", "name": "Todo", "type": "unstarted" } } }
    ] });
    let issues = vec![
        issue("KRO-1", &["bot"], 3.0),
        issue("KRO-2", &["bot", "hard"], 1.0),
        issue("KRO-3", &["bot", "needs-design"], 2.0),
        issue("KRO-4", &[], 4.0),
        blocked,
    ];
    let server = with_rules(issues, 5, TWO_RULES).await;

    let listed = server.ok("pickup_ls", json!({})).await;
    assert_eq!(listed["max_workers"], 5);
    assert_eq!(listed["active"], 0);
    let said: Vec<(String, String)> = decisions(&listed["projects"][0]);
    let said: Vec<(&str, &str)> = said.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(
        said,
        [
            ("KRO-5", "blocked"),
            ("KRO-2", "rule hard opus"),
            ("KRO-3", "no_rule"),
            ("KRO-1", "rule bot sonnet"),
            ("KRO-4", "no_rule"),
        ]
    );
    assert_eq!(
        listed["projects"][0]["issues"][0]["blocked_by"],
        json!(["KRO-9"])
    );

    // Looking changed nothing.
    let none = server.ok("worktree_ls", json!({})).await;
    assert_eq!(none["worktrees"], json!([]));
}

#[tokio::test]
async fn a_run_starts_what_the_rules_take_and_moves_each_issue_to_started() {
    let issues = vec![
        issue("KRO-1", &["bot"], 2.0),
        issue("KRO-2", &["hard"], 1.0),
        issue("KRO-3", &[], 3.0),
    ];
    let server = with_rules(issues, 5, TWO_RULES).await;

    let ran = pick_up(&server).await;
    let started: Vec<(&str, &str)> = ran["started"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["issue"].as_str().unwrap(), s["agent"].as_str().unwrap()))
        .collect();
    assert_eq!(started, [("KRO-2", "opus"), ("KRO-1", "sonnet")]);

    let worker = server.settled("app", "feature/kro-2-work").await;
    assert_eq!(worker["state"], "running", "{worker}");
    assert_eq!(worker["agent"], "opus");
    assert_eq!(worker["issue"], "KRO-2");
    assert_eq!(worker["picked_up"], true);
    server.settled("app", "feature/kro-1-work").await;

    // Each is moved to started in Linear, in the team's first such
    // state, by a job of its own.
    let moved = started_in_linear(&server, "KRO-2").await;
    assert_eq!(moved["state"], "started");
    let untouched = server.ok("issue_get", json!({ "issue": "KRO-3" })).await;
    assert_eq!(untouched["state"], "unstarted");

    // So a second run finds nothing more to do.
    let again = pick_up(&server).await;
    assert_eq!(again["started"], json!([]));
    assert_eq!(server.mux.sessions().len(), 2);
}

#[tokio::test]
async fn no_more_picked_up_workers_run_at_once_than_the_cap_and_a_person_s_do_not_count() {
    let issues = vec![
        issue("KRO-1", &["bot"], 1.0),
        issue("KRO-2", &["bot"], 2.0),
        issue("KRO-3", &["bot"], 3.0),
    ];
    let server = with_rules(issues, 1, TWO_RULES).await;

    // A worker a person started is not pickup's to count.
    server
        .ok("worker_spawn", json!({ "repo": "app", "branch": "mine" }))
        .await;
    server.settled("app", "mine").await;

    let first = pick_up(&server).await;
    assert_eq!(first["started"][0]["issue"], "KRO-1");
    assert_eq!(first["started"].as_array().unwrap().len(), 1);
    assert_eq!(first["waiting"], json!(["KRO-2", "KRO-3"]));
    let worker = server.settled("app", "feature/kro-1-work").await;

    // Full: the next run starts nothing.
    let full = pick_up(&server).await;
    assert_eq!(full["started"], json!([]));
    assert_eq!(server.ok("pickup_ls", json!({})).await["active"], 1);

    // When that worker's agent is done there is room for the next.
    server.mux.end(worker["session"].as_str().unwrap());
    server.settled("app", "feature/kro-1-work").await;
    let next = pick_up(&server).await;
    assert_eq!(next["started"][0]["issue"], "KRO-2");
    assert_eq!(next["waiting"], json!(["KRO-3"]));
}

#[tokio::test]
async fn a_repo_pickup_cannot_look_at_says_why() {
    let issues = vec![issue("KRO-1", &["bot"], 1.0)];
    let server = with_rules_and_key(issues, 5, TWO_RULES, None).await;
    let listed = server.ok("pickup_ls", json!({})).await;
    let error = listed["projects"][0]["error"].as_str().unwrap();
    assert!(error.contains("no-such-key"), "{error}");
    let ran = pick_up(&server).await;
    assert_eq!(ran["started"], json!([]));
}

#[tokio::test]
async fn a_repo_s_issues_are_every_open_one_and_say_which_pickup_would_take() {
    let mut backlog = issue("KRO-6", &["bot"], 0.5);
    backlog["state"] = json!({ "id": "state-backlog", "name": "Backlog", "type": "backlog" });
    let mut done = issue("KRO-7", &["bot"], 0.2);
    done["state"] = json!({ "id": "state-done", "name": "Done", "type": "completed" });
    let issues = vec![
        issue("KRO-1", &["bot"], 2.0),
        issue("KRO-4", &[], 1.0),
        backlog,
        done,
    ];
    let server = with_rules(issues, 5, TWO_RULES).await;

    let board = server.ok("repo_issues", json!({ "repo": "app" })).await;
    assert_eq!(board["error"], Value::Null);
    let said: Vec<(String, String)> = decisions(&board);
    let said: Vec<(&str, &str)> = said.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    // Done isn't open; the backlog's is listed, and never picked up.
    assert_eq!(
        said,
        [
            ("KRO-6", "not_unstarted"),
            ("KRO-4", "no_rule"),
            ("KRO-1", "rule bot sonnet"),
        ]
    );
    assert_eq!(board["issues"][0]["state"], "backlog");

    // Pickup itself still sees only what's unstarted.
    let listed = server.ok("pickup_ls", json!({})).await;
    assert_eq!(listed["projects"][0]["issues"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_repo_no_project_names_says_so_when_its_issues_are_asked_for() {
    let server = with_rules(Vec::new(), 5, TWO_RULES).await;
    let path = server.git_repo("other");
    server.register("other", &path).await;
    let reply = server.call("repo_issues", json!({ "repo": "other" })).await;
    let error = reply["error"]["message"].as_str().unwrap();
    assert!(
        error.contains("no project names the repo `other`"),
        "{error}"
    );
}

const FILING_RULES: &str = "\
pickup = [\"hard\", \"bot\", \"big\"]\n\
[rules.hard]\nagent = \"opus\"\nlabels = [\"hard\"]\n\
[rules.bot]\nagent = \"sonnet\"\nlabels = [\"bot\"]\nnot_labels = [\"hard\"]\n\
any = [{ assignee = \"none\", max_priority = \"low\" }, { assignee = \"bob@example.com\" }]\n\
[rules.big]\nagent = \"opus\"\nlabels = [\"bot\", \"big\"]\n";

#[tokio::test]
async fn an_issue_filed_for_a_rule_is_what_that_rule_takes_and_pickup_looks_at_once() {
    let server = with_rules(vec![], 3, FILING_RULES).await;
    let board = server.ok("repo_issues", json!({ "repo": "app" })).await;
    assert_eq!(board["rules"][1]["agent"], "sonnet", "{board}");
    assert_eq!(
        board["rules"][1]["says"],
        "bot · not hard · unassigned, at most low | bob@example.com"
    );
    assert_eq!(board["rules"][1]["alternatives"], 2);

    let new = |rule: Option<&str>, alternative: Option<usize>| {
        json!({ "repo": "app", "title": "Add a thing", "description": "So that.",
                "rule": rule, "alternative": alternative })
    };
    let filed = server.ok("issue_new", new(Some("bot"), None)).await;
    assert_eq!(
        (&filed["rule"], &filed["agent"]),
        (&json!("bot"), &json!("sonnet")),
        "{filed}"
    );
    let id = filed["identifier"].as_str().unwrap().to_string();
    let issue = server.ok("issue_get", json!({ "issue": id })).await;
    assert_eq!(issue["labels"], json!(["bot"]), "{issue}");
    assert_eq!(issue["priority"], 4, "low");
    assert_eq!(issue["description"], "So that.");

    // Its other alternative: assigned to a person; a label Linear hasn't
    // got is made.
    let to_bob = server.ok("issue_new", new(Some("bot"), Some(2))).await;
    let issue = server
        .ok("issue_get", json!({ "issue": to_bob["identifier"] }))
        .await;
    assert_eq!(issue["priority"], 0, "{issue}");
    let hard = server.ok("issue_new", new(Some("hard"), None)).await;
    let issue = server
        .ok("issue_get", json!({ "issue": hard["identifier"] }))
        .await;
    assert_eq!(issue["labels"], json!(["hard"]), "{issue}");
    assert_eq!(hard["agent"], "opus");

    // No rule: nothing is asked to take it.
    let plain = server.ok("issue_new", new(None, None)).await;
    assert!(plain["rule"].is_null(), "{plain}");

    // Rule big would always be taken by rule bot first: refused, not filed.
    let refused = server.call("issue_new", new(Some("big"), None)).await;
    assert!(
        refused.to_string().contains("rule bot comes first"),
        "{refused}"
    );
    // Filed in Backlog: never picked up, so no rule may be named.
    let mut held = new(None, None);
    held["state"] = json!("backlog");
    let held = server.ok("issue_new", held).await;
    assert!(held["rule"].is_null(), "{held}");
    let issue = server
        .ok("issue_get", json!({ "issue": held["identifier"] }))
        .await;
    assert_eq!(issue["state"], "backlog", "{issue}");
    let mut refused = new(Some("bot"), None);
    refused["state"] = json!("backlog");
    let refused = server.call("issue_new", refused).await;
    assert!(
        refused.to_string().contains("only takes an unstarted"),
        "{refused}"
    );

    let board = server.ok("repo_issues", json!({ "repo": "app" })).await;
    assert_eq!(board["issues"].as_array().unwrap().len(), 5, "{board}");
    // The open states the team has, in order: what a new issue can be in.
    assert_eq!(board["states"], json!(["backlog", "unstarted", "started"]));
}

#[tokio::test]
async fn an_issue_filed_blocked_by_another_is_picked_up_only_once_that_one_is_done() {
    let server = idle_with_rules(vec![], 3, FILING_RULES).await;
    let first = server
        .ok("issue_new", json!({ "repo": "app", "title": "First" }))
        .await;
    let first = first["identifier"].as_str().unwrap().to_string();
    let second = server
        .ok(
            "issue_new",
            json!({ "repo": "app", "title": "Second", "rule": "bot", "blocked_by": [first] }),
        )
        .await;
    assert_eq!(second["rule"], "bot", "{second}");
    let second = second["identifier"].as_str().unwrap().to_string();
    let issue = server.ok("issue_get", json!({ "issue": second })).await;
    assert_eq!(
        issue["blocked_by"],
        json!([{ "identifier": first, "done": false }]),
        "{issue}"
    );

    let listed = server.ok("pickup_ls", json!({})).await;
    assert!(
        decisions(&listed["projects"][0]).contains(&(second.clone(), "blocked".to_string())),
        "{listed}"
    );
    let ran = pick_up(&server).await;
    assert_eq!(ran["started"], json!([]), "{ran}");

    server
        .ok("issue_set", json!({ "issue": first, "state": "completed" }))
        .await;
    let listed = server.ok("pickup_ls", json!({})).await;
    assert!(
        decisions(&listed["projects"][0])
            .contains(&(second.clone(), "rule bot sonnet".to_string())),
        "{listed}"
    );
    // Filing it for a rule queued a pickup of its own, which may have
    // run since: whichever pickup started it, it has one worker, and
    // nothing failed.
    let ran = pick_up(&server).await;
    assert_eq!(ran["failed"], json!([]), "{ran}");
    let listed = server.ok("worktree_ls", json!({ "repo": "app" })).await;
    let workers: Vec<&Value> = listed["worktrees"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["issue"] == second)
        .collect();
    assert_eq!(workers.len(), 1, "{listed}");
    assert_eq!(workers[0]["picked_up"], true, "{listed}");
}

#[tokio::test]
async fn a_blocker_that_is_not_an_issue_is_refused_naming_it_and_nothing_is_filed() {
    let server = with_rules(vec![], 3, FILING_RULES).await;
    for (wrong, names) in [
        (json!(["KRO-99"]), "no issue `KRO-99`"),
        (json!(["nope"]), "`nope`"),
    ] {
        let refused = server
            .call(
                "issue_new",
                json!({ "repo": "app", "title": "Blocked", "blocked_by": wrong }),
            )
            .await;
        assert!(refused.to_string().contains(names), "{refused}");
    }
    let board = server.ok("repo_issues", json!({ "repo": "app" })).await;
    assert_eq!(board["issues"], json!([]), "{board}");
}

#[tokio::test]
async fn with_no_rules_an_issue_is_filed_with_the_assignee_labels_and_priority_named() {
    let url = linear(json!([]), json!([])).await;
    let server = with_rules_at(&url, 3, "", Some(LINEAR_KEY)).await;
    let new = |assignee: &str, labels: Value| {
        json!({ "repo": "app", "title": "Add a thing", "assignee": assignee,
                "labels": labels, "priority": "high" })
    };

    let mine = server.ok("issue_new", new("me", json!(["BOT"]))).await;
    assert!(mine["rule"].is_null(), "{mine}");
    let id = mine["identifier"].as_str().unwrap();
    let issue = server.ok("issue_get", json!({ "issue": id })).await;
    assert_eq!(issue["labels"], json!(["bot"]), "{issue}");
    assert_eq!(issue["priority"], 2, "high");
    assert_eq!(filed_in_linear(&url, id).await["assigneeId"], "u-me");

    // A bot user, by its name.
    let to_bot = server.ok("issue_new", new("nit-bot", json!([]))).await;
    let id = to_bot["identifier"].as_str().unwrap();
    assert_eq!(filed_in_linear(&url, id).await["assigneeId"], "u-bot");

    let board = server.ok("repo_issues", json!({ "repo": "app" })).await;
    let filed = board["issues"].as_array().unwrap().len();
    assert_eq!(filed, 2, "{board}");

    // Wrong: refused, naming it, and nothing filed.
    for (wrong, names) in [
        (new("nobody@example.com", json!([])), "`nobody@example.com`"),
        (new("sam", json!([])), "`sam` is more than one"),
        (new("me", json!(["bot", "nonesuch"])), "`nonesuch`"),
    ] {
        let refused = server.call("issue_new", wrong).await;
        assert!(refused.to_string().contains(names), "{refused}");
    }
    let board = server.ok("repo_issues", json!({ "repo": "app" })).await;
    assert_eq!(board["issues"].as_array().unwrap().len(), filed, "{board}");
}

#[tokio::test]
async fn with_a_rule_labels_named_add_to_its_and_an_assignee_or_priority_replaces_its() {
    let url = linear(json!([]), json!([])).await;
    let server = with_rules_at(&url, 3, FILING_RULES, Some(LINEAR_KEY)).await;
    // Rule bot's second alternative is assigned to Bob, at any priority.
    let filed = server
        .ok(
            "issue_new",
            json!({ "repo": "app", "title": "Add a thing", "rule": "bot", "alternative": 2,
                    "labels": ["bot"], "priority": "urgent" }),
        )
        .await;
    assert_eq!(filed["rule"], "bot", "{filed}");
    let id = filed["identifier"].as_str().unwrap();
    let issue = server.ok("issue_get", json!({ "issue": id })).await;
    assert_eq!(issue["labels"], json!(["bot"]), "{issue}");
    assert_eq!(issue["priority"], 1, "urgent");
    assert_eq!(filed_in_linear(&url, id).await["assigneeId"], "u-bob");

    // Assigned to me instead, rule bot wouldn't take it: refused.
    let refused = server
        .call(
            "issue_new",
            json!({ "repo": "app", "title": "Add a thing", "rule": "bot", "alternative": 2,
                    "assignee": "me" }),
        )
        .await;
    assert!(
        refused.to_string().contains("rule bot wouldn't take it"),
        "{refused}"
    );
}

/// Rules defined once, by name: `app` tries `hard` then `bot`, and `api`
/// only `bot`.
const NAMED_RULES: &str = "\
pickup = [\"hard\", \"bot\"]\n\
[projects.api]\nrepo = \"api\"\npickup = [\"bot\"]\n\
[rules.hard]\nagent = \"opus\"\nlabels = [\"hard\"]\n\
[rules.bot]\nagent = \"sonnet\"\nlabels = [\"bot\"]\n";

#[tokio::test]
async fn one_rule_attached_to_two_repos_takes_issues_in_both() {
    let issues = vec![
        issue("KRO-1", &["bot"], 1.0),
        issue("KRO-2", &["hard"], 2.0),
    ];
    let server = with_rules(issues, 5, NAMED_RULES).await;
    let path = server.git_repo("api");
    server.register("api", &path).await;

    let listed = server.ok("pickup_ls", json!({})).await;
    let said = |repo: &str| -> Vec<String> {
        let repos = listed["projects"].as_array().unwrap();
        let repo = repos.iter().find(|r| r["project"] == repo).unwrap();
        decisions(repo)
            .into_iter()
            .map(|(id, what)| format!("{id}: {what}"))
            .collect()
    };
    assert_eq!(
        said("app"),
        ["KRO-1: rule bot sonnet", "KRO-2: rule hard opus"]
    );
    assert_eq!(said("api"), ["KRO-1: rule bot sonnet", "KRO-2: no_rule"]);

    // Each repo's rules, by name, in the order they are tried.
    let board = server.ok("repo_issues", json!({ "repo": "app" })).await;
    let names: Vec<&str> = board["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["rule"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["hard", "bot"]);
}

#[tokio::test]
async fn an_issue_filed_for_a_rule_by_name_is_what_that_rule_takes() {
    let server = with_rules(vec![], 3, NAMED_RULES).await;
    let filed = server
        .ok(
            "issue_new",
            json!({ "repo": "app", "title": "Add a thing", "rule": "hard" }),
        )
        .await;
    assert_eq!(
        (&filed["rule"], &filed["agent"]),
        (&json!("hard"), &json!("opus")),
        "{filed}"
    );
    let issue = server
        .ok("issue_get", json!({ "issue": filed["identifier"] }))
        .await;
    assert_eq!(issue["labels"], json!(["hard"]), "{issue}");

    let refused = server
        .call(
            "issue_new",
            json!({ "repo": "app", "title": "Add a thing", "rule": "ghost" }),
        )
        .await;
    assert!(
        refused
            .to_string()
            .contains("no pickup rule `ghost`: it has hard, bot"),
        "{refused}"
    );
}
