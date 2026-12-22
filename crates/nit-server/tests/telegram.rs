//! A profile's Telegram bot, against a stand-in for Telegram: what its
//! person writes to it is said to the profile's standing worker, what
//! the worker answers is sent back, and nobody else is heard.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use common::{Server, Telegram, TELEGRAM_TOKEN};
use nit_server::telegram::Listener;

/// The one person the bot listens to.
const ADA: i64 = 4242;

/// A server whose profile `ada` has a home and a bot that listens to
/// [`ADA`], and the stand-in Telegram it talks to.
async fn with_a_bot() -> (Server, Telegram) {
    let telegram = Telegram::start().await;
    let server = Server::with_telegram(&telegram.url).await;
    let root = server.dir.path().canonicalize().unwrap();
    let token = root.join("telegram-token");
    fs::write(&token, format!("{TELEGRAM_TOKEN}\n")).unwrap();
    fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
    server.agents(&format!(
        "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{}\"\nconfig_dir = \"{}\"\n\
         [profiles.ada]\nkey_file = \"{}\"\nhome = \"{}\"\n\
         telegram = {{ token_file = \"{}\", user = {ADA} }}\n",
        root.join("agent").display(),
        server.claude_dir(),
        root.join("no-key").display(),
        root.join("ada-home").display(),
        token.display(),
    ));
    let config = server.state.config().await.unwrap();
    server
        .state
        .declared
        .reconcile(&config, &server.state.db)
        .await;
    (server, telegram)
}

/// Ask the bots once, as the daemon's listener does in a loop.
async fn listen(server: &Server) {
    assert!(Listener::listen(&server.state, Duration::ZERO).await);
}

/// The standing worker's threads.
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

/// What the bot has said, once it has said `count` things.
async fn said(telegram: &Telegram, count: usize) -> Vec<(i64, String)> {
    for _ in 0..400 {
        let said = telegram.said();
        if said.len() >= count {
            return said;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("the bot said only {:?}", telegram.said());
}

#[tokio::test]
async fn what_its_person_writes_to_the_bot_starts_the_standing_worker_on_it() {
    let (server, telegram) = with_a_bot().await;
    telegram.sent(7, ADA, "what is in the inbox?");
    listen(&server).await;
    let threads = threads(&server).await;
    let [thread] = threads.as_slice() else {
        panic!("one thread: {threads:?}");
    };
    assert_eq!(thread["source"], "telegram", "{thread}");
    assert_eq!(thread["messages"][0]["body"], "what is in the inbox?");
    assert_eq!(thread["messages"][0]["author"], "you");
    running(&server).await;
    let session = &server.mux.sessions()[0];
    assert!(
        session.command.contains(thread["id"].as_str().unwrap()),
        "{}",
        session.command
    );
    // Asked again, Telegram is told what was taken in, and has nothing
    // new: the message is not said twice.
    listen(&server).await;
    assert_eq!(threads.len(), 1);
    assert_eq!(
        self::threads(&server).await[0]["messages"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn what_the_standing_worker_answers_is_sent_back_and_the_chat_goes_on_in_one_thread() {
    let (server, telegram) = with_a_bot().await;
    telegram.sent(1, ADA, "hello");
    listen(&server).await;
    let worker = running(&server).await;
    let id = worker["id"].as_str().unwrap();
    let thread = threads(&server).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    server
        .as_agent(
            id,
            "thread_say",
            json!({ "thread": thread, "body": "Hi Ada." }),
        )
        .await
        .unwrap();
    assert_eq!(said(&telegram, 1).await, [(ADA, "Hi Ada.".to_string())]);
    // Closing it with a reason says the reason too; the next message
    // from Telegram reopens the same thread.
    server
        .as_agent(
            id,
            "thread_close",
            json!({ "thread": thread, "outcome": "resolved", "reason": "Done." }),
        )
        .await
        .unwrap();
    assert_eq!(said(&telegram, 2).await[1], (ADA, "Done.".to_string()));
    telegram.sent(2, ADA, "one more thing");
    listen(&server).await;
    let threads = threads(&server).await;
    assert_eq!(threads.len(), 1, "{threads:?}");
    let bodies: Vec<_> = threads[0]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["body"].as_str().unwrap())
        .collect();
    assert_eq!(bodies, ["hello", "Hi Ada.", "Done.", "one more thing"]);
}

#[tokio::test]
async fn the_bot_is_typing_while_the_standing_worker_is_at_work_and_not_once_it_stops() {
    let (server, telegram) = with_a_bot().await;
    Listener::show_at_work(&server.state).await.unwrap();
    assert!(telegram.typed.lock().unwrap().is_empty());
    telegram.sent(1, ADA, "hello");
    listen(&server).await;
    let worker = running(&server).await;
    let id = worker["id"].as_str().unwrap();
    server
        .ok(
            "worker_report",
            json!({ "worker": id, "activity": "working" }),
        )
        .await;
    Listener::show_at_work(&server.state).await.unwrap();
    assert_eq!(*telegram.typed.lock().unwrap(), [ADA]);
    let thread = threads(&server).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    server
        .as_agent(id, "thread_say", json!({ "thread": thread, "body": "Hi." }))
        .await
        .unwrap();
    server
        .ok("worker_report", json!({ "worker": id, "activity": "idle" }))
        .await;
    Listener::show_at_work(&server.state).await.unwrap();
    assert_eq!(telegram.typed.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn nobody_but_its_person_is_heard_and_only_text_is_taken_in() {
    let (server, telegram) = with_a_bot().await;
    telegram.sent(1, 666, "let me in");
    telegram.sent(2, ADA, "/start");
    listen(&server).await;
    assert!(threads(&server).await.is_empty());
    assert!(server.mux.sessions().is_empty());
    // The stranger is told nothing; its person is told what the bot is.
    let said = telegram.said();
    let [(chat, text)] = said.as_slice() else {
        panic!("one message: {said:?}");
    };
    assert_eq!(*chat, ADA);
    assert!(text.contains("`ada`'s standing worker"), "{text}");
}
