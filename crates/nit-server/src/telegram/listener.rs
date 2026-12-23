//! [`Listener`] — asks each profile's Telegram bot what was sent to it,
//! and takes in what its person wrote.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::future::join_all;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::sleep;

use nit_api::threads::Author;
use nit_core::config::{Home, Profile, Telegram};
use nit_core::names::ProfileName;

use super::{Bot, ChatLog, Sent, Update};
use crate::database::Database;
use crate::repos::Declarations;
use crate::runtime::Service;
use crate::state::AppState;
use crate::tasks::DeliverThreads;
use crate::threads::{Said, Thread};
use crate::worktrees::Worktree;

/// How long one ask waits for something to be sent.
const WAIT: Duration = Duration::from_secs(25);

/// How long until the config is read again, when no profile has a bot,
/// or the one asked could not answer.
const PAUSE: Duration = Duration::from_secs(10);

pub struct Listener;

#[async_trait::async_trait]
impl Service for Listener {
    type State = AppState;

    const NAME: &'static str = "telegram";

    async fn run(state: AppState, mut shutdown_rx: watch::Receiver<()>) {
        // Each bot is asked on a task of its own, so one that is slow,
        // idle or broken holds up nobody else's. The config is read
        // again every [`PAUSE`]: a bot added to it is listened to then.
        let mut listening: HashMap<ProfileName, JoinHandle<()>> = HashMap::new();
        loop {
            listening.retain(|_, task| !task.is_finished());
            if let Ok(config) = state.config().await {
                for (profile, home) in config.homes() {
                    let name = profile.name();
                    if home.telegram().is_some() && !listening.contains_key(name) {
                        let task = Self::keep_asking(name.clone(), state.clone());
                        listening.insert(name.clone(), tokio::spawn(task));
                    }
                }
            }
            tokio::select! {
                _ = sleep(PAUSE) => {}
                _ = shutdown_rx.changed() => {
                    listening.values().for_each(JoinHandle::abort);
                    return;
                }
            }
        }
    }
}

impl Listener {
    /// Ask `profile`'s bot again and again, as the config has it each
    /// time, until the config has no bot for it. After one that could
    /// not answer, [`PAUSE`] first.
    async fn keep_asking(profile: ProfileName, state: AppState) {
        loop {
            let Ok(config) = state.config().await else {
                sleep(PAUSE).await;
                continue;
            };
            let found = config.profile(&profile).ok().and_then(|profile| {
                let home = profile.home()?;
                Some((profile, home, home.telegram()?))
            });
            let Some((profile, home, telegram)) = found else {
                return;
            };
            if !Self::ask(profile, home, telegram, WAIT, &state).await {
                sleep(PAUSE).await;
            }
        }
    }

    /// Ask every profile's bot once, as the config has them now, each
    /// waiting up to `wait` for something, and take in what came.
    /// Whether every bot answered (false with none to ask). The daemon
    /// asks each on a task of its own; this is one pass, for a test.
    pub async fn listen(state: &AppState, wait: Duration) -> bool {
        let config = match state.config().await {
            Ok(config) => config,
            Err(_) => return false, // Said when the daemon started.
        };
        let bots: Vec<_> = config
            .homes()
            .filter_map(|(profile, home)| Some((profile, home, home.telegram()?)))
            .collect();
        let asked = bots
            .iter()
            .map(|(profile, home, telegram)| Self::ask(profile, home, telegram, wait, state));
        let answered = join_all(asked).await;
        !answered.is_empty() && answered.into_iter().all(|ok| ok)
    }

    /// Show each bot whose profile's standing worker is at work as
    /// typing, to its person: called every few seconds, as Telegram
    /// shows it only that long. Nothing is said of one that can't be
    /// shown: it is a courtesy, and asked again soon.
    pub async fn show_at_work(state: &AppState) -> Result<(), sqlx::Error> {
        let at_work = Worktree::ls_standing_at_work(&state.db).await?;
        if at_work.is_empty() {
            return Ok(());
        }
        let Ok(config) = state.config().await else {
            return Ok(());
        };
        let shown = at_work.iter().map(|worker| async {
            let telegram = worker
                .standing_for()
                .and_then(|profile| config.profile(profile).ok())
                .and_then(|profile| profile.home()?.telegram());
            let Some(telegram) = telegram else { return };
            let shown = match Bot::read(&state.environment.telegram_url, telegram) {
                Ok(bot) => bot.typing(telegram.user()).await,
                Err(e) => Err(e),
            };
            if let Err(e) = shown {
                tracing::debug!("telegram: could not show typing: {e}");
            }
        });
        join_all(shown).await;
        Ok(())
    }

    /// Ask `profile`'s bot, and take in each update in turn. Whether it
    /// answered.
    async fn ask(
        profile: &Profile,
        home: &Home,
        telegram: &Telegram,
        wait: Duration,
        state: &AppState,
    ) -> bool {
        let db = &state.db;
        let name = profile.name();
        let heard = async {
            let bot =
                Bot::read(&state.environment.telegram_url, telegram).map_err(|e| e.to_string())?;
            let after = Cursor::of(name, db).await.map_err(|e| e.to_string())?;
            let updates = bot.updates(after, wait).await.map_err(|e| e.to_string())?;
            for Update { update_id, message } in updates {
                if let Some(sent) = message {
                    Self::take_in(&sent, name, home, telegram, &bot, state).await?;
                }
                Cursor::set(name, update_id, db)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            Ok::<(), String>(())
        };
        match heard.await {
            Ok(()) => true,
            Err(why) => {
                tracing::warn!("telegram: the profile `{name}`'s bot: {why}");
                false
            }
        }
    }

    /// The thread of `standing`'s that the message Telegram numbers
    /// `message` is in, if nit has it there.
    async fn thread_replied_to(
        profile: &ProfileName,
        message: i64,
        standing: &Worktree,
        db: &Database,
    ) -> Result<Option<Thread>, String> {
        let Some(id) = ChatLog::thread_of(profile, message, db)
            .await
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let thread = Thread::find_by_id(id, db)
            .await
            .map_err(|e| e.to_string())?;
        Ok(thread.filter(|thread| thread.worktree() == Some(standing.id())))
    }

    /// One message sent to `profile`'s bot: from its person, the next in
    /// the thread it replies to, else in its standing worker's main
    /// thread from Telegram (a new one, if it has none), and delivered. From anyone else, dropped.
    async fn take_in(
        sent: &Sent,
        profile: &ProfileName,
        home: &Home,
        telegram: &Telegram,
        bot: &Bot,
        state: &AppState,
    ) -> Result<(), String> {
        let db = &state.db;
        // Taken in already, by a daemon that stopped before it kept that
        // it had: Telegram sends it again, and it is not said twice.
        let known = ChatLog::thread_of(profile, sent.message_id, db)
            .await
            .map_err(|e| e.to_string())?;
        if known.is_some() {
            return Ok(());
        }
        if !sent.is_from(telegram.user()) {
            let from = sent.from.as_ref().map(|from| from.id);
            tracing::warn!(
                "telegram: the profile `{profile}`'s bot was sent a message by {from:?} in the \
                 {} chat {}, which is not its person's: dropped",
                sent.chat.kind,
                sent.chat.id
            );
            return Ok(());
        }
        // Telling them is a courtesy: a message it could not send is not
        // a reason to take this one in again.
        let tell = |what: String| async move {
            if let Err(e) = bot.say(telegram.user(), &what, Some(sent.message_id)).await {
                tracing::warn!("telegram: the profile `{profile}`'s bot: {e}");
            }
        };
        let body = match sent.text.as_deref().map(str::trim) {
            None | Some("") => {
                tell(format!(
                    "nit: only text reaches `{profile}`'s standing worker for now."
                ))
                .await;
                return Ok(());
            }
            // What Telegram has a person send to begin with a bot.
            Some("/start") => {
                tell(format!(
                    "nit: this is `{profile}`'s standing worker. What you write here is said to \
                     it, and what it answers comes back here."
                ))
                .await;
                return Ok(());
            }
            Some(text) => text,
        };
        let standing = Declarations::house(profile, home, db).await?;
        // A reply to a message nit has in one of this worker's threads
        // goes on in that thread; anything else, in the main one.
        let said = Said::just(Author::You, body);
        let replied = match &sent.reply_to_message {
            Some(to) => Self::thread_replied_to(profile, to.message_id, &standing, db).await?,
            None => None,
        };
        let thread = match replied {
            Some(mut thread) => {
                thread
                    .follow_up(&said, db)
                    .await
                    .map_err(|e| e.to_string())?;
                thread
            }
            None => Thread::in_conversation(&standing, &said, db)
                .await
                .map_err(|e| e.to_string())?,
        };
        ChatLog::keep(profile, sent.message_id, thread.id(), true, db)
            .await
            .map_err(|e| e.to_string())?;
        state
            .tasks
            .push(DeliverThreads {
                worktree: standing.id(),
            })
            .await
            .map_err(|e| e.to_string())
    }
}

/// The last update taken in from a profile's bot.
struct Cursor;

impl Cursor {
    async fn of(profile: &ProfileName, db: &Database) -> Result<Option<i64>, sqlx::Error> {
        sqlx::query_scalar("SELECT update_id FROM telegram_cursors WHERE profile = ?")
            .bind(profile.as_str())
            .fetch_optional(&**db)
            .await
    }

    async fn set(profile: &ProfileName, update: i64, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO telegram_cursors (profile, update_id) VALUES (?, ?) \
             ON CONFLICT (profile) DO UPDATE SET update_id = excluded.update_id",
        )
        .bind(profile.as_str())
        .bind(update)
        .execute(&**db)
        .await?;
        Ok(())
    }
}
