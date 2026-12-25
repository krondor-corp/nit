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
use nit_api::threads::{Author, Source};
use nit_server::outbox::Outbox;
use nit_server::repos::Repo;
use nit_server::tasks::SendTelegram;
use nit_server::telegram::Listener;
use nit_server::threads::{Anchor, NewThread, Thread};
use nit_server::worktrees::Worktree;

/// The one person the bot listens to.
const ADA: i64 = 4242;

/// `[profiles.<name>]` with a home and a bot that listens to [`ADA`],
/// its token `token` in a file of its own.
fn profile(server: &Server, name: &str, token: &str) -> String {
    let root = server.dir.path().canonicalize().unwrap();
    let file = root.join(format!("{name}-token"));
    fs::write(&file, format!("{token}\n")).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    format!(
        "[profiles.{name}]\nkey_file = \"{}\"\nhome = \"{}\"\n\
         telegram = {{ token_file = \"{}\", user = {ADA} }}\n",
        root.join("no-key").display(),
        root.join(format!("{name}-home")).display(),
        file.display(),
    )
}

/// A server with `profiles`, and the stand-in Telegram it talks to.
async fn with_bots(profiles: &[(&str, &str)]) -> (Server, Telegram) {
    let telegram = Telegram::start().await;
    let server = Server::with_telegram(&telegram.url).await;
    let root = server.dir.path().canonicalize().unwrap();
    let mut text = format!(
        "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{}\"\nconfig_dir = \"{}\"\n",
        root.join("agent").display(),
        server.claude_dir(),
    );
    for (name, token) in profiles {
        text.push_str(&profile(&server, name, token));
    }
    server.agents(&text);
    let config = server.state.config().await.unwrap();
    server
        .state
        .declared
        .reconcile(&config, &server.state.db)
        .await;
    (server, telegram)
}

/// A server whose profile `ada` has a home and a bot that listens to
/// [`ADA`], and the stand-in Telegram it talks to.
async fn with_a_bot() -> (Server, Telegram) {
    with_bots(&[("ada", TELEGRAM_TOKEN)]).await
}

/// The standing worker of `profile`, once its session is up.
async fn running_in(server: &Server, profile: &str) -> Value {
    for _ in 0..400 {
        let worker = server.settled(profile, "home").await;
        if worker["state"] == "running" {
            return worker;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("`{profile}`'s standing worker never ran");
}

/// Have the outbox sent again, as the scheduler does each minute.
async fn send_again(server: &Server) {
    server.state.tasks.push(SendTelegram {}).await.unwrap();
}

/// Ask the bots once, as the daemon's listener does in a loop.
async fn listen(server: &Server) {
    assert!(Listener::listen(&server.state, Duration::ZERO).await);
}

/// Say `body` as the agent of `worker` in `thread`.
async fn answer(server: &Server, worker: &Value, thread: &str, body: &str) {
    server
        .as_agent(
            worker["id"].as_str().unwrap(),
            "thread_say",
            json!({ "thread": thread, "body": body }),
        )
        .await
        .unwrap();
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

/// Wait until nit has everything in the outbox as `state`. Telegram has
/// a message (see [`said`]) before nit has kept that it was sent, and
/// which thread it is in.
async fn outbox_is(server: &Server, state: &str) {
    let mut rows = Vec::new();
    for _ in 0..400 {
        rows = Outbox::ls(&server.state.db).await.unwrap();
        if rows.iter().all(|(_, _, now, _)| now == state) {
            return;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("the outbox is not all {state}: {rows:?}");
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
async fn an_answer_is_sent_as_a_reply_to_what_it_answers_and_only_the_first_is() {
    let (server, telegram) = with_a_bot().await;
    telegram.sent(7, ADA, "hello");
    listen(&server).await;
    let worker = running(&server).await;
    let id = worker["id"].as_str().unwrap();
    let thread = threads(&server).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    for body in ["Hi Ada.", "One more thing."] {
        server
            .as_agent(id, "thread_say", json!({ "thread": thread, "body": body }))
            .await
            .unwrap();
    }
    said(&telegram, 2).await;
    assert_eq!(telegram.answering(), [Some(7), None]);
}

#[tokio::test]
async fn a_reply_to_one_of_the_bot_s_messages_goes_on_in_that_message_s_thread() {
    let (server, telegram) = with_a_bot().await;
    // Two threads in the one chat: the main one, and one nit started
    // there (as a schedule's run is), each answered by the bot.
    telegram.sent(1, ADA, "hello");
    listen(&server).await;
    let worker = running(&server).await;
    let id = worker["id"].as_str().unwrap();
    let main = threads(&server).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let config = server.state.config().await.unwrap();
    let (_, home) = config.homes().next().unwrap();
    let place = Repo::named(home.place(), &server.state.db).await.unwrap();
    let standing = Worktree::stand(&place, &server.state.db).await.unwrap();
    let new = NewThread {
        source: Source::Telegram,
        external_id: Some("a-run"),
        ..NewThread::in_nit(
            &standing,
            Anchor::Worker,
            Author::Nit,
            "Check the dependencies.",
        )
    };
    let run = Thread::create(&new, &server.state.db).await.unwrap();
    let run = run.id().to_string();
    for (thread, body) in [(&main, "Hi Ada."), (&run, "Two are outdated.")] {
        server
            .as_agent(id, "thread_say", json!({ "thread": thread, "body": body }))
            .await
            .unwrap();
        // One at a time, so the bot's numbers are in this order.
        said(&telegram, if thread == &main { 1 } else { 2 }).await;
    }
    outbox_is(&server, "sent").await;
    // The bot's messages are 1001 (main) and 1002 (the run's), and
    // Telegram numbers a chat's messages in the order they come. A reply
    // to the run's answer goes on in the run's thread; a plain message,
    // and a reply to something nit does not have, in the main one.
    telegram.replied(2002, ADA, "which two?", 1002);
    telegram.sent(2003, ADA, "and how are you?");
    telegram.replied(2004, ADA, "about this", 555);
    listen(&server).await;
    let bodies = |thread: &Value| -> Vec<String> {
        let messages = thread["messages"].as_array().unwrap();
        messages
            .iter()
            .map(|m| m["body"].as_str().unwrap().to_string())
            .collect()
    };
    let all = threads(&server).await;
    let of = |id: &str| all.iter().find(|t| t["id"] == id).unwrap();
    assert_eq!(
        bodies(of(&run)),
        ["Check the dependencies.", "Two are outdated.", "which two?"]
    );
    assert_eq!(
        bodies(of(&main)),
        ["hello", "Hi Ada.", "and how are you?", "about this"]
    );
    // The answer in the run's thread is a reply to the question there.
    server
        .as_agent(
            id,
            "thread_say",
            json!({ "thread": run, "body": "serde and tokio." }),
        )
        .await
        .unwrap();
    said(&telegram, 3).await;
    assert_eq!(telegram.answering()[2], Some(2002));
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

#[tokio::test]
async fn its_person_writing_in_a_group_the_bot_is_in_is_not_heard() {
    let (server, telegram) = with_a_bot().await;
    telegram.sent_in_a_group(1, ADA, "hello all");
    listen(&server).await;
    assert!(threads(&server).await.is_empty());
    assert!(telegram.said().is_empty());
}

#[tokio::test]
async fn a_long_answer_is_sent_in_parts_and_a_reply_to_any_part_finds_its_thread() {
    let (server, telegram) = with_a_bot().await;
    telegram.sent(7, ADA, "tell me everything");
    listen(&server).await;
    let worker = running(&server).await;
    let thread = threads(&server).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let long = format!("{}\n", "x".repeat(99)).repeat(60);
    answer(&server, &worker, &thread, &long).await;
    let parts = said(&telegram, 2).await;
    assert_eq!(parts.len(), 2);
    assert_eq!(format!("{}{}", parts[0].1, parts[1].1), long);
    // Only the first is a reply to what it answers.
    assert_eq!(telegram.answering(), [Some(7), None]);
    outbox_is(&server, "sent").await;
    // The second part is the bot's 1002: a reply to it goes on here.
    telegram.replied(2000, ADA, "the last bit?", 1002);
    listen(&server).await;
    let threads = threads(&server).await;
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0]["messages"][2]["body"], "the last bit?");
}

#[tokio::test]
async fn a_part_that_failed_is_sent_again_without_the_parts_before_it() {
    let (server, telegram) = with_a_bot().await;
    telegram.sent(7, ADA, "tell me everything");
    listen(&server).await;
    let worker = running(&server).await;
    let thread = threads(&server).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    // Telegram takes the first part, and is in trouble for the second.
    // Nothing is said before it: a job still ending from that could send
    // the second part again before the test asks.
    let long = format!("{}\n", "x".repeat(99)).repeat(60);
    telegram.fail(&[0, 500]);
    answer(&server, &worker, &thread, &long).await;
    said(&telegram, 1).await;
    outbox_is(&server, "pending").await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(telegram.said().len(), 1, "{:?}", telegram.said());
    // Tried again: the second part arrives, and the first not twice.
    send_again(&server).await;
    let parts = said(&telegram, 2).await;
    assert_eq!(parts.len(), 2);
    assert_eq!(format!("{}{}", parts[0].1, parts[1].1), long);
}

#[tokio::test]
async fn a_message_telegram_refuses_is_given_up_on_and_does_not_hold_back_the_next() {
    let (server, telegram) = with_a_bot().await;
    telegram.sent(7, ADA, "hello");
    listen(&server).await;
    let worker = running(&server).await;
    let thread = threads(&server).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    // Refused outright, each of the five times it is tried.
    telegram.fail(&[400, 400, 400, 400, 400]);
    answer(&server, &worker, &thread, "unsendable").await;
    // Tried again each minute, as the scheduler has it, until nit gives
    // up and says so in the thread.
    let mut last = Value::Null;
    for _ in 0..100 {
        let messages = threads(&server).await[0]["messages"].clone();
        last = messages.as_array().unwrap().last().unwrap().clone();
        if last["author"] == "nit" {
            break;
        }
        send_again(&server).await;
        sleep(Duration::from_millis(200)).await;
    }
    assert!(
        last["body"]
            .as_str()
            .unwrap()
            .contains("could not send this to Telegram after 5 tries"),
        "{last}"
    );
    assert!(telegram.said().is_empty());
    // What is said next still goes out.
    telegram.fail(&[]);
    answer(&server, &worker, &thread, "sendable").await;
    assert_eq!(said(&telegram, 1).await[0].1, "sendable");
}

#[tokio::test]
async fn one_profile_s_broken_bot_does_not_hold_up_another_s() {
    let (server, telegram) =
        with_bots(&[("ada", "000:not-the-token"), ("bea", TELEGRAM_TOKEN)]).await;
    // Something to answer in each: said in nit, in a thread from
    // Telegram, as a schedule's run is.
    let mut asked = Vec::new();
    for name in ["ada", "bea"] {
        let config = server.state.config().await.unwrap();
        let (_, home) = config
            .homes()
            .find(|(profile, _)| profile.name().as_str() == name)
            .unwrap();
        let place = Repo::named(home.place(), &server.state.db).await.unwrap();
        let standing = Worktree::stand(&place, &server.state.db).await.unwrap();
        let new = NewThread {
            source: Source::Telegram,
            external_id: Some(name),
            ..NewThread::in_nit(&standing, Anchor::Worker, Author::Nit, "Check in.")
        };
        let thread = Thread::create(&new, &server.state.db).await.unwrap();
        server
            .ok(
                "thread_comment",
                json!({ "repo": name, "branch": "home", "body": "go" }),
            )
            .await;
        asked.push((name, thread.id().to_string()));
    }
    // Ada's answer is first in the outbox, and her bot's token is wrong.
    for (name, thread) in &asked {
        let worker = running_in(&server, name).await;
        answer(&server, &worker, thread, &format!("from {name}")).await;
    }
    assert_eq!(said(&telegram, 1).await, [(ADA, "from bea".to_string())]);
}

#[tokio::test]
async fn others_at_work_in_the_home_are_not_who_the_bot_speaks_for_or_to() {
    let (server, telegram) = with_a_bot().await;
    server
        .ok(
            "worker_spawn",
            json!({ "repo": "ada", "branch": "letters", "prompt": "Write." }),
        )
        .await;
    let other = server.settled("ada", "letters").await;
    let id = other["id"].as_str().unwrap();
    let report = json!({ "worker": id, "activity": "working" });
    server.ok("worker_report", report).await;
    Listener::show_at_work(&server.state).await.unwrap();
    assert!(telegram.typed.lock().unwrap().is_empty());

    telegram.sent(1, ADA, "hello");
    listen(&server).await;
    let standing = running(&server).await;
    let threads = threads(&server).await;
    let sent: Vec<&Value> = threads
        .iter()
        .filter(|t| t["source"] == "telegram")
        .collect();
    assert_eq!(sent.len(), 1, "{threads:?}");
    assert_eq!(sent[0]["worktree"], standing["id"], "{threads:?}");
    // What the other says in its own thread is not sent to the chat.
    let task = threads.iter().find(|t| t["worktree"] == id).unwrap();
    let say = json!({ "thread": task["id"], "body": "Written." });
    server.as_agent(id, "thread_say", say).await.unwrap();
    send_again(&server).await;
    assert!(telegram.said().is_empty(), "{:?}", telegram.said());
}
