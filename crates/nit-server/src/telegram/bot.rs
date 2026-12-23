//! [`Bot`] — a profile's Telegram bot: what was sent to it, and saying
//! something in a chat.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use nit_core::config::Telegram;

pub const TELEGRAM_API_URL: &str = "https://api.telegram.org";

/// The most characters Telegram takes in one message.
const MOST_CHARS: usize = 4096;

/// How much longer than the long poll itself a call may take.
const SLACK: Duration = Duration::from_secs(10);

/// How long showing the bot as typing may take: it is asked again in a
/// few seconds, so a slow answer is not worth waiting for.
const TYPING_WITHIN: Duration = Duration::from_secs(3);

/// One client for every call: its connections to Telegram are kept, not
/// made again for each (typing is shown every few seconds).
static HTTP: LazyLock<reqwest::Client> = LazyLock::new(reqwest::Client::new);

#[derive(Debug, thiserror::Error)]
pub enum TelegramError {
    #[error("the Telegram token file {path}: {error}")]
    Unreadable { path: PathBuf, error: io::Error },
    #[error("the Telegram token file {0} is empty")]
    Empty(PathBuf),
    /// Telegram could not be asked, or did not answer.
    #[error("Telegram could not be reached: {0}")]
    Http(String),
    #[error("Telegram refused ({code}): {description}")]
    Refused { code: i64, description: String },
}

impl TelegramError {
    /// Whether it is worth asking again as it is: Telegram was not
    /// reached, is in trouble itself, or said to slow down.
    pub fn passing(&self) -> bool {
        match self {
            TelegramError::Http(_) => true,
            TelegramError::Refused { code, .. } => *code >= 500 || *code == 429,
            TelegramError::Unreadable { .. } | TelegramError::Empty(_) => false,
        }
    }
}

/// Something that happened to the bot, in the order Telegram numbers
/// them. Only a message is read; anything else has none.
#[derive(Debug, Clone, Deserialize)]
pub struct Update {
    pub update_id: i64,
    #[serde(default)]
    pub message: Option<Sent>,
}

/// A message sent to the bot.
#[derive(Debug, Clone, Deserialize)]
pub struct Sent {
    /// Telegram's number for it, in its chat.
    pub message_id: i64,
    /// The message it was written as a reply to, if it was.
    #[serde(default)]
    pub reply_to_message: Option<Replied>,
    #[serde(default)]
    pub from: Option<Sender>,
    pub chat: Chat,
    /// Left out for a photo, a voice note, a sticker.
    #[serde(default)]
    pub text: Option<String>,
}

/// A message, as far as nit reads one it was not sent: its number.
#[derive(Debug, Clone, Deserialize)]
pub struct Replied {
    pub message_id: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sender {
    pub id: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Chat {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
}

impl Sent {
    /// Whether `user` wrote it, to the bot alone: not in a group the bot
    /// was added to, where others would read the answer.
    pub fn is_from(&self, user: i64) -> bool {
        self.chat.kind == "private" && self.from.as_ref().is_some_and(|from| from.id == user)
    }
}

/// What Telegram answers every call with.
#[derive(Deserialize)]
struct Answer<T> {
    ok: bool,
    result: Option<T>,
    #[serde(default)]
    error_code: Option<i64>,
    #[serde(default)]
    description: Option<String>,
}

pub struct Bot {
    /// Telegram's API, with the bot's token: never shown.
    base: String,
}

impl Bot {
    /// The bot `telegram` names, at `url`, with its token as its file
    /// has it now (so a new token needs no restart).
    pub fn read(url: &str, telegram: &Telegram) -> Result<Self, TelegramError> {
        let path = telegram.token_file().to_path_buf();
        let read = fs::read_to_string(&path).map_err(|error| TelegramError::Unreadable {
            path: path.clone(),
            error,
        })?;
        let token = read.trim();
        if token.is_empty() {
            return Err(TelegramError::Empty(path));
        }
        Ok(Self {
            base: format!("{}/bot{token}", url.trim_end_matches('/')),
        })
    }

    /// What was sent to the bot after the update numbered `after`,
    /// oldest first: waiting up to `wait` for something, when there is
    /// nothing yet. Asking confirms everything up to `after`, which
    /// Telegram then forgets.
    pub async fn updates(
        &self,
        after: Option<i64>,
        wait: Duration,
    ) -> Result<Vec<Update>, TelegramError> {
        let mut asked = json!({ "timeout": wait.as_secs(), "allowed_updates": ["message"] });
        if let Some(after) = after {
            asked["offset"] = json!(after + 1);
        }
        self.call("getUpdates", &asked, wait + SLACK).await
    }

    /// Say `part` in `chat`, as it is written (no formatting is read
    /// into it): one message, a reply to the message numbered
    /// `answering` if one is given (and said all the same if that
    /// message is gone). Telegram's number for what was said. `part` is
    /// one of [`parts`]: no longer than Telegram takes.
    pub async fn say(
        &self,
        chat: i64,
        part: &str,
        answering: Option<i64>,
    ) -> Result<i64, TelegramError> {
        let mut asked = json!({ "chat_id": chat, "text": part });
        if let Some(answering) = answering {
            asked["reply_parameters"] =
                json!({ "message_id": answering, "allow_sending_without_reply": true });
        }
        let sent: Replied = self.call("sendMessage", &asked, SLACK).await?;
        Ok(sent.message_id)
    }

    /// Show the bot as typing in `chat`, which Telegram does for a few
    /// seconds, or until the bot says something.
    pub async fn typing(&self, chat: i64) -> Result<(), TelegramError> {
        let asked = json!({ "chat_id": chat, "action": "typing" });
        let _: Value = self.call("sendChatAction", &asked, TYPING_WITHIN).await?;
        Ok(())
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        asked: &Value,
        within: Duration,
    ) -> Result<T, TelegramError> {
        // The URL holds the token: no error carries it.
        let unreached = |e: reqwest::Error| TelegramError::Http(e.without_url().to_string());
        let answer: Answer<T> = HTTP
            .post(format!("{}/{method}", self.base))
            .timeout(within)
            .json(asked)
            .send()
            .await
            .map_err(unreached)?
            .json()
            .await
            .map_err(unreached)?;
        match (answer.ok, answer.result) {
            (true, Some(result)) => Ok(result),
            _ => Err(TelegramError::Refused {
                code: answer.error_code.unwrap_or(0),
                description: answer
                    .description
                    .unwrap_or_else(|| "it did not say why".to_string()),
            }),
        }
    }
}

/// `text` in pieces Telegram takes, cut at a line's end where one is
/// near enough: each is one message. None, for nothing but space.
pub fn parts(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest: Vec<char> = text.chars().collect();
    while rest.len() > MOST_CHARS {
        let cut = rest[..MOST_CHARS]
            .iter()
            .rposition(|c| *c == '\n')
            .filter(|at| *at > MOST_CHARS / 2)
            .map_or(MOST_CHARS, |at| at + 1);
        parts.push(rest.drain(..cut).collect());
    }
    parts.push(rest.into_iter().collect());
    parts.retain(|part: &String| !part.trim().is_empty());
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_message_is_cut_at_a_line_s_end_into_pieces_telegram_takes() {
        assert_eq!(parts("hello"), ["hello"]);
        assert!(parts("  \n").is_empty());
        let line = format!("{}\n", "é".repeat(999));
        let cut = parts(&line.repeat(5));
        assert_eq!(cut.len(), 2);
        assert_eq!(cut[0].chars().count(), 4000);
        assert_eq!(cut[1].chars().count(), 1000);
        let unbroken = parts(&"x".repeat(5000));
        assert_eq!(unbroken[0].len(), MOST_CHARS);
        assert_eq!(unbroken[1].len(), 5000 - MOST_CHARS);
    }
}
