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
    let config = format!(
        "[profiles.krondor]\nkey_file = \"{k}/krondor\"\nteam = \"KRO\"\n\
         [profiles.work]\nkey_file = \"{k}/work\"\nteam = \"WEB\"\n\
         [repos.nit]\nprofile = \"krondor\"\n\
         [repos.app]\nprofile = \"work\"\n{more}",
        k = keys.display()
    );
    fs::write(server.state.paths.config_file(), config).unwrap();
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
