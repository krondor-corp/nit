//! Telegram: the chat a profile's standing worker is talked to in.
//!
//! A profile with a `home` may name a bot (`telegram = { token_file,
//! user }`). nit holds the bot: it asks Telegram for what was sent to it
//! ([`Listener`], a long poll, so nothing needs to reach this machine),
//! and what the one `user` it listens to wrote is the next message in
//! the standing worker's thread from Telegram, delivered like any other.
//! What the agent says in that thread goes back through the
//! [`outbox`](crate::outbox), sent by
//! [`SendTelegram`](crate::tasks::SendTelegram). Anyone else's message is
//! dropped, and said in the log.
//!
//! Calls go to Telegram's Bot API over HTTP, at `NIT_TELEGRAM_URL` (a
//! stand-in, in tests). The token is read from its file at each use, and
//! is in no error or log: it is part of every URL, so a failed call's
//! error is given without its URL.

mod bot;
mod listener;

pub use bot::{Bot, Sent, TelegramError, Update, TELEGRAM_API_URL};
pub use listener::Listener;
