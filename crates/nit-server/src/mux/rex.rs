//! Rex: a session per worker, through the `rex` command line.

use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::time::sleep;

use super::{run, Launch, Multiplexer, MuxError};

const PROGRAM: &str = "rex";
/// Between typing and Enter: an agent's input box can swallow an Enter
/// that arrives in the same read as the text.
const BEFORE_ENTER: Duration = Duration::from_millis(150);

pub struct Rex {
    /// `--server`: a host's label or a server address. Unset is the
    /// account's local Rex server.
    server: Option<String>,
}

impl Rex {
    pub fn new(server: Option<String>) -> Self {
        Self { server }
    }

    async fn rex(&self, args: &[&str]) -> Result<String, MuxError> {
        let mut all = Vec::with_capacity(args.len() + 2);
        if let Some(server) = &self.server {
            all.extend(["--server", server.as_str()]);
        }
        all.extend_from_slice(args);
        let output = run(PROGRAM, &all).await?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    async fn sessions(&self) -> Result<Vec<String>, MuxError> {
        let listed = self.rex(&["ls", "--json"]).await?;
        let json: Value = serde_json::from_str(&listed).map_err(|e| unexpected(e.to_string()))?;
        Ok(json["sessions"]
            .as_array()
            .map(|sessions| {
                sessions
                    .iter()
                    .filter_map(|s| s["session_id"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default())
    }
}

fn unexpected(what: String) -> MuxError {
    MuxError::Unexpected {
        program: PROGRAM,
        what,
    }
}

/// The id of the session `rex new --json` made.
fn created_session(json: &str) -> Result<String, MuxError> {
    let value: Value = serde_json::from_str(json).map_err(|e| unexpected(e.to_string()))?;
    value["session_id"]
        .as_str()
        .or_else(|| value["session"]["session_id"].as_str())
        .map(str::to_string)
        .ok_or_else(|| unexpected(format!("no session_id in {json}")))
}

#[async_trait]
impl Multiplexer for Rex {
    fn name(&self) -> &'static str {
        "rex"
    }

    async fn start(&self, launch: &Launch<'_>) -> Result<String, MuxError> {
        let cwd = launch.cwd.to_string_lossy();
        let made = self
            .rex(&[
                "new",
                launch.label,
                "--cwd",
                &cwd,
                "--json",
                "--",
                "sh",
                "-c",
                launch.command,
            ])
            .await?;
        created_session(&made)
    }

    async fn send(&self, session: &str, text: &str) -> Result<(), MuxError> {
        self.rex(&["send", "--session", session, "--", text])
            .await?;
        sleep(BEFORE_ENTER).await;
        self.rex(&["send-key", "--session", session, "enter"])
            .await?;
        Ok(())
    }

    async fn alive(&self, session: &str) -> Result<bool, MuxError> {
        Ok(self.sessions().await?.iter().any(|s| s == session))
    }

    async fn kill(&self, session: &str) -> Result<(), MuxError> {
        if !self.alive(session).await? {
            return Ok(());
        }
        self.rex(&["kill", session]).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_session_s_id_is_read_from_rex_s_json() {
        let flat = r#"{"revision": 1, "session_id": "session:01a1", "label": "x"}"#;
        assert_eq!(created_session(flat).unwrap(), "session:01a1");
        let nested = r#"{"session": {"session_id": "session:02b2"}}"#;
        assert_eq!(created_session(nested).unwrap(), "session:02b2");
        assert!(matches!(
            created_session(r#"{"label": "x"}"#),
            Err(MuxError::Unexpected { .. })
        ));
    }
}
