//! [`ChatLog`] — which thread each message in a profile's Telegram chat
//! belongs to.

use uuid::Uuid;

use nit_core::names::ProfileName;

use crate::database::{Database, DbUuid};

pub struct ChatLog;

impl ChatLog {
    /// Keep that the message Telegram numbers `message`, in `profile`'s
    /// chat, is in `thread`: written by its person, or said by the bot.
    pub async fn keep(
        profile: &ProfileName,
        message: i64,
        thread: Uuid,
        by_person: bool,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO telegram_messages (profile, message_id, thread_id, by_person) \
             VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING",
        )
        .bind(profile.as_str())
        .bind(message)
        .bind(DbUuid::from(thread))
        .bind(by_person)
        .execute(&**db)
        .await?;
        Ok(())
    }

    /// The thread the message Telegram numbers `message` is in, if nit
    /// has it.
    pub async fn thread_of(
        profile: &ProfileName,
        message: i64,
        db: &Database,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        let found: Option<DbUuid> = sqlx::query_scalar(
            "SELECT thread_id FROM telegram_messages WHERE profile = ? AND message_id = ?",
        )
        .bind(profile.as_str())
        .bind(message)
        .fetch_optional(&**db)
        .await?;
        Ok(found.map(Into::into))
    }

    /// What the bot's next message in `thread` answers: the person's
    /// newest message there, when nothing has been said in the thread
    /// since. None once it is answered, so only the first of several
    /// answers is sent as a reply.
    pub async fn unanswered(thread: Uuid, db: &Database) -> Result<Option<i64>, sqlx::Error> {
        let newest: Option<(i64, bool)> = sqlx::query_as(
            "SELECT message_id, by_person FROM telegram_messages WHERE thread_id = ? \
             ORDER BY message_id DESC LIMIT 1",
        )
        .bind(DbUuid::from(thread))
        .fetch_optional(&**db)
        .await?;
        Ok(newest.filter(|(_, by_person)| *by_person).map(|(id, _)| id))
    }
}
