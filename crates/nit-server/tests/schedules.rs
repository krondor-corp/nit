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
