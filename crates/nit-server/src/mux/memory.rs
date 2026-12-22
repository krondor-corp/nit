//! A multiplexer that starts nothing: it remembers what it was asked.
//! For tests, and for running the server where no multiplexer is wanted.

use std::path::PathBuf;
use std::sync::Mutex;

use async_trait::async_trait;

use super::{Launch, Multiplexer, MuxError, Opening};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub group: String,
    pub label: String,
    pub cwd: PathBuf,
    pub command: String,
    /// Everything typed into it, in order.
    pub sent: Vec<String>,
    pub alive: bool,
}

#[derive(Default)]
pub struct Memory {
    sessions: Mutex<Vec<Session>>,
    /// When set, `start` fails with this.
    refuse: Mutex<Option<String>>,
    /// When set, `send` fails with this.
    deaf: Mutex<Option<String>>,
}

impl Memory {
    /// Every session ever started, oldest first.
    pub fn sessions(&self) -> Vec<Session> {
        self.sessions.lock().unwrap().clone()
    }

    /// The session's command exits.
    pub fn end(&self, id: &str) {
        for session in self.sessions.lock().unwrap().iter_mut() {
            if session.id == id {
                session.alive = false;
            }
        }
    }

    /// Make every later `start` fail, saying `why`.
    pub fn refuse(&self, why: &str) {
        *self.refuse.lock().unwrap() = Some(why.to_string());
    }

    /// Make every later `send` fail, saying `why`: the session is there,
    /// but nothing can be typed into it.
    pub fn deafen(&self, why: &str) {
        *self.deaf.lock().unwrap() = Some(why.to_string());
    }
}

#[async_trait]
impl Multiplexer for Memory {
    fn name(&self) -> &'static str {
        "memory"
    }

    async fn start(&self, launch: &Launch<'_>) -> Result<String, MuxError> {
        if let Some(why) = self.refuse.lock().unwrap().clone() {
            return Err(MuxError::Failed {
                command: "start".to_string(),
                output: why,
            });
        }
        let mut sessions = self.sessions.lock().unwrap();
        let id = format!("memory:{}", sessions.len() + 1);
        sessions.push(Session {
            id: id.clone(),
            group: launch.group.to_string(),
            label: launch.label.to_string(),
            cwd: launch.cwd.to_path_buf(),
            command: launch.command.to_string(),
            sent: Vec::new(),
            alive: true,
        });
        Ok(id)
    }

    async fn send(&self, session: &str, text: &str) -> Result<(), MuxError> {
        if let Some(why) = self.deaf.lock().unwrap().clone() {
            return Err(MuxError::Failed {
                command: "send".to_string(),
                output: why,
            });
        }
        let mut sessions = self.sessions.lock().unwrap();
        match sessions.iter_mut().find(|s| s.id == session && s.alive) {
            Some(found) => {
                found.sent.push(text.to_string());
                Ok(())
            }
            None => Err(MuxError::Failed {
                command: "send".to_string(),
                output: format!("no session {session}"),
            }),
        }
    }

    async fn alive(&self, session: &str) -> Result<bool, MuxError> {
        Ok(self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .any(|s| s.id == session && s.alive))
    }

    async fn running(&self) -> Result<Vec<String>, MuxError> {
        Ok(self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.alive)
            .map(|s| s.id.clone())
            .collect())
    }

    async fn kill(&self, session: &str) -> Result<(), MuxError> {
        self.end(session);
        Ok(())
    }

    async fn open(&self, session: &str, _in_tmux: bool) -> Result<Opening, MuxError> {
        Ok(Opening::new(&["memory", "open", session], false))
    }
}
