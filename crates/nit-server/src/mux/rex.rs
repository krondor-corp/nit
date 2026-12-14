//! Rex: a session per repo and a window in it per worker, through the
//! `rex` command line.

use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::Mutex;
use tokio::time::sleep;

use super::{run, Launch, Multiplexer, MuxError, Opening};

const PROGRAM: &str = "rex";
/// Between typing and Enter: an agent's input box can swallow an Enter
/// that arrives in the same read as the text.
const BEFORE_ENTER: Duration = Duration::from_millis(150);

pub struct Rex {
    /// `--server`: a host's label or a server address. Unset is the
    /// user's local Rex server.
    server: Option<String>,
    /// Held while a session is found or made, so two workers starting in
    /// one group at once don't each make a session for it.
    starting: Mutex<()>,
}

impl Rex {
    pub fn new(server: Option<String>) -> Self {
        Self {
            server,
            starting: Mutex::new(()),
        }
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

    /// Every session: its id and its label.
    async fn sessions(&self) -> Result<Vec<(String, String)>, MuxError> {
        let listed = self.rex(&["ls", "--json"]).await?;
        let json: Value = serde_json::from_str(&listed).map_err(|e| unexpected(e.to_string()))?;
        Ok(json["sessions"]
            .as_array()
            .map(|sessions| {
                sessions
                    .iter()
                    .filter_map(|s| {
                        let id = s["session_id"].as_str()?;
                        let label = s["label"].as_str().unwrap_or_default();
                        Some((id.to_string(), label.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// The ids of a session's windows.
    async fn windows(&self, session: &str) -> Result<Vec<String>, MuxError> {
        let listed = self
            .rex(&["window", "ls", "--session", session, "-q", "--short=false"])
            .await?;
        Ok(listed.lines().map(str::to_string).collect())
    }

    /// The session a window is in, if the window is still there.
    async fn session_of(&self, window: &str) -> Result<Option<String>, MuxError> {
        for (session, _) in self.sessions().await? {
            if self.windows(&session).await?.iter().any(|w| w == window) {
                return Ok(Some(session));
            }
        }
        Ok(None)
    }

    /// The session a window is in, which every command that names the
    /// window must be given: Rex looks for a window only in the session
    /// it is told, else its default one.
    async fn session_with(&self, window: &str) -> Result<String, MuxError> {
        self.session_of(window)
            .await?
            .ok_or_else(|| unexpected(format!("no session has window {window}")))
    }
}

fn unexpected(what: String) -> MuxError {
    MuxError::Unexpected {
        program: PROGRAM,
        what,
    }
}

/// The id of the window `rex new --json` or `rex window new --json` made.
fn created_window(json: &str) -> Result<String, MuxError> {
    let value: Value = serde_json::from_str(json).map_err(|e| unexpected(e.to_string()))?;
    value["window_id"]
        .as_str()
        .or_else(|| value["initial_windows"][0]["window_id"].as_str())
        .map(str::to_string)
        .ok_or_else(|| unexpected(format!("no window_id in {json}")))
}

/// A worker is a window; its group (its repo) is a session. What the
/// other methods take is the window's id.
#[async_trait]
impl Multiplexer for Rex {
    fn name(&self) -> &'static str {
        "rex"
    }

    async fn start(&self, launch: &Launch<'_>) -> Result<String, MuxError> {
        let cwd = launch.cwd.to_string_lossy();
        let _starting = self.starting.lock().await;
        let session = self
            .sessions()
            .await?
            .into_iter()
            .find(|(_, label)| label == launch.group)
            .map(|(id, _)| id);
        let made = match session {
            // `--focus=false`: a person looking at another worker in this
            // session is not pulled away from it.
            Some(session) => {
                self.rex(&[
                    "window",
                    "new",
                    "--session",
                    &session,
                    launch.label,
                    "--focus=false",
                    "--cwd",
                    &cwd,
                    "--json",
                    "--",
                    "sh",
                    "-c",
                    launch.command,
                ])
                .await?
            }
            None => {
                self.rex(&[
                    "new",
                    launch.group,
                    "--window",
                    launch.label,
                    "--cwd",
                    &cwd,
                    "--json",
                    "--",
                    "sh",
                    "-c",
                    launch.command,
                ])
                .await?
            }
        };
        created_window(&made)
    }

    async fn send(&self, window: &str, text: &str) -> Result<(), MuxError> {
        let session = self.session_with(window).await?;
        self.rex(&[
            "send",
            "--session",
            &session,
            "--window",
            window,
            "--",
            text,
        ])
        .await?;
        sleep(BEFORE_ENTER).await;
        self.rex(&[
            "send-key",
            "--session",
            &session,
            "--window",
            window,
            "enter",
        ])
        .await?;
        Ok(())
    }

    async fn alive(&self, window: &str) -> Result<bool, MuxError> {
        Ok(self.session_of(window).await?.is_some())
    }

    async fn running(&self) -> Result<Vec<String>, MuxError> {
        let mut windows = Vec::new();
        for (session, _) in self.sessions().await? {
            windows.extend(self.windows(&session).await?);
        }
        Ok(windows)
    }

    async fn kill(&self, window: &str) -> Result<(), MuxError> {
        let Some(group) = self.session_of(window).await? else {
            return Ok(());
        };
        self.rex(&["window", "close", "--session", &group, window])
            .await?;
        // Rex keeps a session whose last window closed. One nit made is
        // not left behind empty.
        if self.windows(&group).await?.is_empty() {
            self.rex(&["kill", &group]).await?;
        }
        Ok(())
    }

    async fn open(&self, window: &str, _in_tmux: bool) -> Result<Opening, MuxError> {
        let session = self.session_with(window).await?;
        Ok(opening(self.server.as_deref(), &session, window))
    }
}

/// Rex shows the window in its own client, wherever that is; the
/// terminal asking is left as it was.
fn opening(server: Option<&str>, session: &str, window: &str) -> Opening {
    let mut command = vec![PROGRAM];
    if let Some(server) = server {
        command.extend(["--server", server]);
    }
    command.extend(["window", "focus", "--session", session, window]);
    Opening::new(&command, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_opened_by_focusing_it_in_its_session_in_rex_s_own_client() {
        assert_eq!(
            opening(None, "session:9", "window:01a1"),
            Opening::new(
                &[
                    "rex",
                    "window",
                    "focus",
                    "--session",
                    "session:9",
                    "window:01a1"
                ],
                false
            )
        );
        assert_eq!(
            opening(Some("box"), "session:9", "window:01a1"),
            Opening::new(
                &[
                    "rex",
                    "--server",
                    "box",
                    "window",
                    "focus",
                    "--session",
                    "session:9",
                    "window:01a1"
                ],
                false
            )
        );
    }

    #[test]
    fn the_new_window_s_id_is_read_from_rex_s_json() {
        let window = r#"{"window_id": "window:01a1", "block_ids": [], "revision": 2}"#;
        assert_eq!(created_window(window).unwrap(), "window:01a1");
        let session =
            r#"{"session_id": "session:9", "initial_windows": [{"window_id": "window:02b2"}]}"#;
        assert_eq!(created_window(session).unwrap(), "window:02b2");
        assert!(matches!(
            created_window(r#"{"session_id": "session:9"}"#),
            Err(MuxError::Unexpected { .. })
        ));
    }
}
