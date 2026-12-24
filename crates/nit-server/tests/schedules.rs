//! A profile's schedules, through the real server: said to the
//! profile's standing worker when due, once, and where its person will
//! read the answer.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use chrono::{DateTime, Local, TimeZone};
use serde_json::{json, Value};
use tokio::time::sleep;

use common::{Server, Telegram, TELEGRAM_TOKEN};
use nit_server::schedules::Run;

/// Give `server` a profile `ada` with a home, a schedule `deps` due at
/// six on Mondays, and `more` under the profile.
async fn scheduled(server: &Server, more: &str) {
    let root = server.dir.path().canonicalize().unwrap();
    server.agents(&format!(
        "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{}\"\nconfig_dir = \"{}\"\n\
         [profiles.ada]\nkey_file = \"{}\"\nhome = \"{}\"\n{more}\
         [[profiles.ada.schedules]]\nname = \"deps\"\ncron = \"0 6 * * 1\"\n\
         prompt = \"Check the dependencies.\"\n",
        root.join("agent").display(),
        server.claude_dir(),
        root.join("no-key").display(),
        root.join("ada-home").display(),
    ));
}

/// A minute on the host's clock. 2026-12-21 is a Monday.
fn at(day: u32, hour: u32, minute: u32) -> DateTime<Local> {
    Local
        .with_ymd_and_hms(2026, 12, day, hour, minute, 0)
        .unwrap()
}

async fn threads(server: &Server) -> Vec<Value> {
    let listed = server.ok("thread_ls", json!({ "repo": "ada" })).await;
    listed["threads"].as_array().unwrap().clone()
}

/// The standing worker, once its session is up.
async fn running(server: &Server) -> Value {
    for _ in 0..400 {
        let worker = server.settled("ada", "home").await;
        if worker["state"] == "running" {
            return worker;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("the standing worker never ran");
}

#[tokio::test]
async fn a_due_schedule_is_said_to_the_standing_worker_once_and_starts_it() {
    let server = Server::new().await;
    scheduled(&server, "").await;
    // Not due: a Tuesday, and a Monday a minute late.
    Run::due(at(22, 6, 0), &server.state).await;
    Run::due(at(21, 6, 1), &server.state).await;
    assert!(server.ok("repo_ls", json!({})).await["repos"]
        .as_array()
        .unwrap()
        .is_empty());
    // Due, and looked at twice in its minute: said once, by nit, naming
    // the schedule.
    Run::due(at(21, 6, 0), &server.state).await;
    Run::due(at(21, 6, 0), &server.state).await;
    let threads = threads(&server).await;
    let [thread] = threads.as_slice() else {
        panic!("one thread: {threads:?}");
    };
    assert_eq!(thread["source"], "nit", "{thread}");
    let message = &thread["messages"][0];
    assert_eq!(message["author"], "nit", "{thread}");
    let body = message["body"].as_str().unwrap();
    assert!(body.starts_with("Scheduled: `deps` (0 6 * * 1)."), "{body}");
    assert!(body.ends_with("Check the dependencies."), "{body}");
    // It is delivered like anything said to the worker: its session
    // starts, told the thread to read.
    running(&server).await;
    let session = &server.mux.sessions()[0];
    assert!(
        session.command.contains(thread["id"].as_str().unwrap()),
        "{}",
        session.command
    );
    // The next Monday is another run, in a thread of its own.
    Run::due(at(28, 6, 0), &server.state).await;
    assert_eq!(self::threads(&server).await.len(), 2);
}

#[tokio::test]
async fn a_schedule_is_said_to_the_standing_worker_and_no_other_in_its_home() {
    let server = Server::new().await;
    scheduled(&server, "").await;
    let standing = standing(&server).await;
    let spawn = json!({ "repo": "ada", "branch": "letters" });
    server.ok("worker_spawn", spawn).await;
    server.settled("ada", "letters").await;
    Run::due(at(21, 6, 0), &server.state).await;
    let threads = threads(&server).await;
    assert_eq!(threads.len(), 1, "{threads:?}");
    assert_eq!(threads[0]["worktree"], standing.as_str(), "{threads:?}");
}

#[tokio::test]
async fn with_a_bot_a_run_is_in_the_chat_s_thread_and_its_answer_goes_to_telegram() {
    let telegram = Telegram::start().await;
    let server = Server::with_telegram(&telegram.url).await;
    let token = server.dir.path().canonicalize().unwrap().join("token");
    fs::write(&token, format!("{TELEGRAM_TOKEN}\n")).unwrap();
    fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
    let bot = format!(
        "telegram = {{ token_file = \"{}\", user = 4242 }}\n",
        token.display()
    );
    scheduled(&server, &bot).await;
    Run::due(at(21, 6, 0), &server.state).await;
    let threads = threads(&server).await;
    let [thread] = threads.as_slice() else {
        panic!("one thread: {threads:?}");
    };
    assert_eq!(thread["source"], "telegram", "{thread}");
    let worker = running(&server).await;
    server
        .as_agent(
            worker["id"].as_str().unwrap(),
            "thread_say",
            json!({ "thread": thread["id"], "body": "Two are outdated." }),
        )
        .await
        .unwrap();
    for _ in 0..400 {
        if !telegram.said().is_empty() {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(telegram.said(), [(4242, "Two are outdated.".to_string())]);
    // Each run is a thread of its own in the chat, not the main one.
    Run::due(at(28, 6, 0), &server.state).await;
    assert_eq!(self::threads(&server).await.len(), 2);
}

#[tokio::test]
async fn a_schedule_whose_prompt_file_can_t_be_read_says_nothing() {
    let server = Server::new().await;
    let root = server.dir.path().canonicalize().unwrap();
    server.agents(&format!(
        "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{}\"\nconfig_dir = \"{}\"\n\
         [profiles.ada]\nkey_file = \"{}\"\nhome = \"{}\"\n\
         [[profiles.ada.schedules]]\nname = \"inbox\"\ncron = \"* * * * *\"\n\
         prompt_file = \"{}\"\n",
        root.join("agent").display(),
        server.claude_dir(),
        root.join("no-key").display(),
        root.join("ada-home").display(),
        root.join("inbox.md").display(),
    ));
    Run::due(at(21, 6, 0), &server.state).await;
    assert!(server.mux.sessions().is_empty());
    // Nor one with nothing in it.
    fs::write(root.join("inbox.md"), "  \n").unwrap();
    Run::due(at(21, 6, 1), &server.state).await;
    assert!(server.mux.sessions().is_empty());
    // Written since: the next minute's run reads it as it is then.
    fs::write(root.join("inbox.md"), "Tidy the inbox.\n").unwrap();
    Run::due(at(21, 6, 2), &server.state).await;
    let threads = threads(&server).await;
    let body = threads[0]["messages"][0]["body"].as_str().unwrap();
    assert!(body.ends_with("Tidy the inbox."), "{body}");
}

/// The standing worker of `ada`, known to nit as the config has it, and
/// its id.
async fn standing(server: &Server) -> String {
    let config = server.state.config().await.unwrap();
    server
        .state
        .declared
        .reconcile(&config, &server.state.db)
        .await;
    let worker = server.settled("ada", "home").await;
    worker["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_standing_worker_asks_to_be_told_something_once_and_is_when_the_time_comes() {
    let server = Server::new().await;
    scheduled(&server, "").await;
    let worker = standing(&server).await;
    let made = server
        .as_agent(
            &worker,
            "schedule_new",
            json!({ "name": "oven", "in_minutes": 20, "prompt": "Ask whether the oven is off." }),
        )
        .await
        .unwrap();
    assert_eq!(made["profile"], "ada", "{made}");
    assert_eq!(made["from"], "made", "{made}");
    assert!(made["at"].is_string(), "{made}");
    // It sees it among its schedules, beside the config's.
    let listed = server.as_agent(&worker, "schedule_ls", json!({})).await;
    let listed = listed.unwrap()["schedules"].clone();
    let names: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["deps", "oven"]);
    // Not yet; then, once, and it is gone.
    let now = Local::now();
    Run::due(now + chrono::Duration::minutes(10), &server.state).await;
    assert!(threads(&server).await.is_empty());
    Run::due(now + chrono::Duration::minutes(21), &server.state).await;
    Run::due(now + chrono::Duration::minutes(22), &server.state).await;
    let threads = threads(&server).await;
    let [thread] = threads.as_slice() else {
        panic!("one thread: {threads:?}");
    };
    let body = thread["messages"][0]["body"].as_str().unwrap();
    assert!(body.starts_with("Scheduled: `oven` (once)."), "{body}");
    assert!(body.ends_with("Ask whether the oven is off."), "{body}");
    let left = server.ok("schedule_ls", json!({ "profile": "ada" })).await;
    assert_eq!(left["schedules"].as_array().unwrap().len(), 1, "{left}");
}

#[tokio::test]
async fn one_it_made_to_repeat_is_said_each_time_until_its_person_removes_it() {
    let server = Server::new().await;
    scheduled(&server, "").await;
    let worker = standing(&server).await;
    server
        .as_agent(
            &worker,
            "schedule_new",
            json!({ "name": "standup", "cron": "30 9 * * 1-5", "prompt": "Say what is open." }),
        )
        .await
        .unwrap();
    Run::due(at(21, 9, 30), &server.state).await;
    Run::due(at(21, 9, 30), &server.state).await;
    Run::due(at(22, 9, 30), &server.state).await;
    Run::due(at(26, 9, 30), &server.state).await; // a Saturday
    let said = threads(&server).await;
    assert_eq!(said.len(), 2, "{said:?}");
    let body = said[0]["messages"][0]["body"].as_str().unwrap();
    assert!(
        body.starts_with("Scheduled: `standup` (30 9 * * 1-5)."),
        "{body}"
    );
    // You remove it, from the terminal: it is not said again.
    let gone = json!({ "profile": "ada", "name": "standup" });
    server.ok("schedule_rm", gone).await;
    Run::due(at(23, 9, 30), &server.state).await;
    assert_eq!(threads(&server).await.len(), 2);
}

#[tokio::test]
async fn a_schedule_that_can_t_be_made_or_removed_is_refused_saying_why() {
    let server = Server::new().await;
    scheduled(&server, "").await;
    let worker = standing(&server).await;
    let ask = |tool: &'static str, args: Value| {
        let (server, worker) = (&server, worker.clone());
        async move { server.as_agent(&worker, tool, args).await.unwrap_err() }
    };
    let new = |more: Value| {
        let mut args = json!({ "name": "later", "prompt": "Look again." });
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        args
    };
    // When, exactly once; a cron nit reads; a time still to come.
    let both = ask(
        "schedule_new",
        new(json!({ "cron": "0 6 * * *", "in_minutes": 5 })),
    )
    .await;
    assert!(both.contains("exactly one of"), "{both}");
    let neither = ask("schedule_new", new(json!({}))).await;
    assert!(neither.contains("exactly one of"), "{neither}");
    let cron = ask("schedule_new", new(json!({ "cron": "daily" }))).await;
    assert!(cron.contains("cron:"), "{cron}");
    let past = ask("schedule_new", new(json!({ "at": "2020-01-01T00:00:00Z" }))).await;
    assert!(past.contains("has passed"), "{past}");
    let now = ask("schedule_new", new(json!({ "in_minutes": 0 }))).await;
    assert!(now.contains("0 is now"), "{now}");
    // A name the config has, or it has made already.
    let declared = json!({ "name": "deps", "in_minutes": 5, "prompt": "x" });
    let taken = ask("schedule_new", declared).await;
    assert!(taken.contains("in the config"), "{taken}");
    server
        .as_agent(&worker, "schedule_new", new(json!({ "in_minutes": 5 })))
        .await
        .unwrap();
    let twice = ask("schedule_new", new(json!({ "in_minutes": 5 }))).await;
    assert!(twice.contains("already"), "{twice}");
    // Another profile's are not its own to make.
    let other = ask(
        "schedule_new",
        new(json!({ "profile": "bea", "in_minutes": 5 })),
    )
    .await;
    assert!(other.contains("standing worker of `ada`"), "{other}");
    // The config's are not removed here, nor one that is not there.
    let config = ask("schedule_rm", json!({ "name": "deps" })).await;
    assert!(config.contains("is in the config"), "{config}");
    let none = ask("schedule_rm", json!({ "name": "nothing" })).await;
    assert!(none.contains("has no schedule"), "{none}");
    // A session that is no profile's standing worker has none.
    let stranger = server
        .as_agent(
            "00000000-0000-4000-8000-000000000000",
            "schedule_new",
            new(json!({ "in_minutes": 5 })),
        )
        .await
        .unwrap_err();
    assert!(
        stranger.contains("only a profile's standing worker"),
        "{stranger}"
    );
}

#[tokio::test]
async fn one_made_again_by_its_name_in_the_same_minute_is_said_again() {
    let telegram = Telegram::start().await;
    let server = Server::with_telegram(&telegram.url).await;
    let token = server.dir.path().canonicalize().unwrap().join("token");
    fs::write(&token, format!("{TELEGRAM_TOKEN}\n")).unwrap();
    fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
    let bot = format!(
        "telegram = {{ token_file = \"{}\", user = 4242 }}\n",
        token.display()
    );
    scheduled(&server, &bot).await;
    let worker = standing(&server).await;
    let once = json!({ "name": "nudge", "in_minutes": 1, "prompt": "Nudge." });
    let later = Local::now() + chrono::Duration::minutes(2);
    for said in 1..=2 {
        server
            .as_agent(&worker, "schedule_new", once.clone())
            .await
            .unwrap();
        Run::due(later, &server.state).await;
        assert_eq!(threads(&server).await.len(), said);
    }
    let left = server.ok("schedule_ls", json!({ "profile": "ada" })).await;
    assert_eq!(left["schedules"].as_array().unwrap().len(), 1, "{left}");
}
