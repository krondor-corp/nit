//! Linear profiles: one daemon working in several Linear workspaces,
//! each with its own key, against stand-ins for two of them behind one
//! API.

mod common;

use std::fs;

use serde_json::json;

use common::{filed_in, linear_by_key, linear_in, linear_issue, Server, Workspace};

const KRONDOR: &str = "lin_api_krondor";
const WORK: &str = "lin_api_work";

/// The two workspaces' own URLs, and a server whose config has a
/// profile for each and a repo in each: `nit` in krondor (team KRO),
/// `app` in work (team WEB). `more` is added to the config.
async fn two_workspaces(more: &str) -> (Server, String, String) {
    let krondor = linear_in(
        Workspace {
            key: KRONDOR,
            viewer: json!({ "id": "u-al", "name": "Al", "email": "al@krondor.example" }),
            teams: vec!["KRO"],
        },
        json!([linear_issue("KRO-12", "Sync loses edits", "")]),
        json!([]),
    )
    .await;
    let work = linear_in(
        Workspace {
            key: WORK,
            viewer: json!({ "id": "u-bo", "name": "Bo", "email": "bo@work.example" }),
            teams: vec!["WEB", "OPS"],
        },
        json!([]),
        json!([]),
    )
    .await;
    let url = linear_by_key(vec![(KRONDOR, krondor.clone()), (WORK, work.clone())]).await;
    let server = Server::with_linear_key(&url, None).await;
    let keys = server.dir.path().join("keys");
    fs::create_dir_all(&keys).unwrap();
    fs::write(keys.join("krondor"), format!("{KRONDOR}\n")).unwrap();
    fs::write(keys.join("work"), format!("{WORK}\n")).unwrap();
    // One harness, so a worker can be spawned in either repo.
    let bin = server.harness("agent", "9.9.9");
    let settings = server.claude_dir();
    let config = format!(
        "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{bin}\"\n\
         config_dir = \"{settings}\"\n\
         [profiles.krondor]\nkey_file = \"{k}/krondor\"\nteam = \"KRO\"\n\
         [profiles.work]\nkey_file = \"{k}/work\"\nteam = \"WEB\"\n\
         [repos.nit]\nprofile = \"krondor\"\n\
         [repos.app]\nprofile = \"work\"\n{more}",
        k = keys.display()
    );
    server.agents(&config);
    for repo in ["nit", "app"] {
        let path = server.git_repo(repo);
        server
            .ok("repo_add", json!({ "name": repo, "path": path }))
            .await;
    }
    (server, krondor, work)
}

#[tokio::test]
async fn one_daemon_files_into_each_workspace_as_that_workspace_s_me() {
    let (server, krondor, work) = two_workspaces("").await;
    let new = |repo: &str| json!({ "repo": repo, "title": "Mine", "assignee": "me" });

    let here = server.ok("issue_new", new("nit")).await;
    assert!(here["identifier"].as_str().unwrap().starts_with("KRO-"));
    let filed = filed_in(&krondor, KRONDOR, here["identifier"].as_str().unwrap()).await;
    assert_eq!(filed["teamId"], "team-kro");
    assert_eq!(filed["assigneeId"], "u-al");

    let there = server.ok("issue_new", new("app")).await;
    assert!(there["identifier"].as_str().unwrap().starts_with("WEB-"));
    let filed = filed_in(&work, WORK, there["identifier"].as_str().unwrap()).await;
    assert_eq!(filed["teamId"], "team-web");
    assert_eq!(filed["assigneeId"], "u-bo");
}

#[tokio::test]
async fn an_issue_named_alone_is_found_in_the_profile_its_team_is_in() {
    let (server, _, _) = two_workspaces("").await;
    // The config puts KRO in krondor.
    let issue = server.ok("issue_get", json!({ "issue": "KRO-12" })).await;
    assert_eq!(issue["title"], "Sync loses edits");
    // OPS is in no config, but work's Linear has it.
    let listed = server.ok("issue_ls", json!({ "team": "OPS" })).await;
    assert_eq!(listed["issues"], json!([]));
    // A team in neither is refused, saying where it looked.
    let nowhere = server.refused("issue_ls", json!({ "team": "ZIM" })).await;
    assert!(
        nowhere.contains("no Linear profile has a team ZIM"),
        "{nowhere}"
    );
    assert!(nowhere.contains("`krondor`, `work`"), "{nowhere}");
}

#[tokio::test]
async fn a_team_key_two_profiles_have_is_refused_until_the_profile_is_named() {
    // A repo in work whose team is also KRO.
    let (server, _, _) =
        two_workspaces("[repos.other]\nprofile = \"work\"\nteam = \"KRO\"\n").await;
    let refused = server
        .refused("issue_get", json!({ "issue": "KRO-12" }))
        .await;
    assert!(
        refused.contains("more than one Linear profile has a team KRO"),
        "{refused}"
    );
    assert!(refused.contains("`krondor`, `work`"), "{refused}");
    assert!(refused.contains("name the profile"), "{refused}");

    let named = json!({ "issue": "KRO-12", "profile": "krondor" });
    let issue = server.ok("issue_get", named).await;
    assert_eq!(issue["identifier"], "KRO-12");
    let unknown = json!({ "issue": "KRO-12", "profile": "home" });
    let unknown = server.refused("issue_get", unknown).await;
    assert!(unknown.contains("no Linear profile `home`"), "{unknown}");
}

/// A worker spawned in `repo`: its id.
async fn worker_in(server: &Server, repo: &str) -> String {
    server
        .ok("worker_spawn", json!({ "repo": repo, "branch": "a" }))
        .await;
    let worker = server.settled(repo, "a").await;
    assert_eq!(worker["state"], "running", "{worker}");
    worker["id"].as_str().unwrap().to_string()
}

/// A second project in krondor, besides the repo `nit`'s own.
const PLANS: &str = "[projects.plans]\nprofile = \"krondor\"\nlinear_project = \"web\"\n";

#[tokio::test]
async fn a_worker_files_in_its_own_project_or_another_of_its_profile() {
    let (server, krondor, _) = two_workspaces(PLANS).await;
    let worker = worker_in(&server, "nit").await;

    let own = server
        .as_agent(&worker, "issue_new", json!({ "title": "Found on the way" }))
        .await
        .unwrap();
    let id = own["identifier"].as_str().unwrap();
    assert!(id.starts_with("KRO-"), "{own}");
    assert_eq!(filed_in(&krondor, KRONDOR, id).await["teamId"], "team-kro");

    let other = json!({ "project": "plans", "title": "For later" });
    let other = server.as_agent(&worker, "issue_new", other).await.unwrap();
    let filed = filed_in(&krondor, KRONDOR, other["identifier"].as_str().unwrap()).await;
    assert_eq!(filed["projectId"], "project-web");
}

#[tokio::test]
async fn a_worker_is_refused_a_project_an_issue_and_a_team_of_another_profile() {
    let (server, _, _) = two_workspaces("").await;
    let worker = worker_in(&server, "nit").await;
    let refused = |said: Result<serde_json::Value, String>| {
        let said = said.unwrap_err();
        assert!(
            said.contains("this worker is in the profile `krondor`")
                || said.contains("this worker is in the Linear profile `krondor`"),
            "{said}"
        );
        said
    };

    let project = json!({ "project": "app", "title": "Elsewhere" });
    let said = refused(server.as_agent(&worker, "issue_new", project).await);
    assert!(said.contains("the project `app`"), "{said}");
    let repo = json!({ "repo": "app", "title": "Elsewhere" });
    refused(server.as_agent(&worker, "issue_new", repo).await);
    // Nothing was filed in work.
    let in_work = server.ok("issue_ls", json!({ "team": "WEB" })).await;
    assert_eq!(in_work["issues"], json!([]));

    // WEB is the config's, in work; OPS is only work's Linear's.
    let said = refused(
        server
            .as_agent(&worker, "issue_get", json!({ "issue": "WEB-1" }))
            .await,
    );
    assert!(said.contains("the team WEB"), "{said}");
    let change = json!({ "issue": "WEB-1", "title": "Renamed" });
    refused(server.as_agent(&worker, "issue_set", change).await);
    let said = refused(
        server
            .as_agent(&worker, "issue_ls", json!({ "team": "OPS" }))
            .await,
    );
    assert!(said.contains("no team OPS"), "{said}");
    let named = json!({ "team": "KRO", "profile": "work" });
    refused(server.as_agent(&worker, "issue_ls", named).await);

    // Its own are reached as before.
    let own = server
        .as_agent(&worker, "issue_get", json!({ "issue": "KRO-12" }))
        .await;
    assert_eq!(own.unwrap()["title"], "Sync loses edits");
}

#[tokio::test]
async fn a_caller_that_is_not_a_worker_names_where_it_files_and_reaches_every_profile() {
    let (server, _, _) = two_workspaces("").await;
    worker_in(&server, "nit").await;

    let unnamed = server
        .refused("issue_new", json!({ "title": "Where?" }))
        .await;
    assert!(unnamed.contains("give `project`"), "{unnamed}");
    let there = json!({ "project": "app", "title": "Over there" });
    let there = server.ok("issue_new", there).await;
    assert!(there["identifier"].as_str().unwrap().starts_with("WEB-"));
    server.ok("issue_ls", json!({ "team": "OPS" })).await;
}
