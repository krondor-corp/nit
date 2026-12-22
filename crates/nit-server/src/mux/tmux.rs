//! tmux: a session per worker, named `<group>-<label>`.

use std::time::Duration;

use async_trait::async_trait;
use tokio::time::sleep;

use super::{run, Launch, Multiplexer, MuxError, Opening};

const PROGRAM: &str = "tmux";
/// Between typing and Enter: an agent's input box can swallow an Enter
/// that arrives in the same read as the text.
const BEFORE_ENTER: Duration = Duration::from_millis(150);

pub struct Tmux {
    /// `-L`: a tmux server of our own, by socket name. Unset is the
    /// user's default server.
    socket: Option<String>,
}

impl Tmux {
    pub fn new(socket: Option<String>) -> Self {
        Self { socket }
    }

    async fn tmux(&self, args: &[&str]) -> Result<String, MuxError> {
        let mut all = Vec::with_capacity(args.len() + 2);
        if let Some(socket) = &self.socket {
            all.extend(["-L", socket.as_str()]);
        }
        all.extend_from_slice(args);
        let output = run(PROGRAM, &all).await?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

/// `<group>-<label>`, without what tmux would misread: `.` and `:` are
/// its window and pane separators.
fn session_name(group: &str, label: &str) -> String {
    format!("{group}-{label}").replace(['.', ':', '/'], "-")
}

#[async_trait]
impl Multiplexer for Tmux {
    fn name(&self) -> &'static str {
        "tmux"
    }

    async fn start(&self, launch: &Launch<'_>) -> Result<String, MuxError> {
        let name = session_name(launch.group, launch.label);
        let cwd = launch.cwd.to_string_lossy();
        self.tmux(&["new-session", "-d", "-s", &name, "-c", &cwd, launch.command])
            .await?;
        Ok(name)
    }

    async fn send(&self, session: &str, text: &str) -> Result<(), MuxError> {
        let target = format!("={session}:");
        self.tmux(&["send-keys", "-t", &target, "-l", "--", text])
            .await?;
        sleep(BEFORE_ENTER).await;
        self.tmux(&["send-keys", "-t", &target, "Enter"]).await?;
        Ok(())
    }

    async fn alive(&self, session: &str) -> Result<bool, MuxError> {
        match self
            .tmux(&["has-session", "-t", &format!("={session}")])
            .await
        {
            Ok(_) => Ok(true),
            // No such session, or no tmux server at all.
            Err(MuxError::Failed { .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn running(&self) -> Result<Vec<String>, MuxError> {
        match self.tmux(&["list-sessions", "-F", "#{session_name}"]).await {
            Ok(listed) => Ok(listed.lines().map(str::to_string).collect()),
            // No tmux server: no sessions.
            Err(MuxError::Failed { .. }) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    async fn kill(&self, session: &str) -> Result<(), MuxError> {
        if !self.alive(session).await? {
            return Ok(());
        }
        self.tmux(&["kill-session", "-t", &format!("={session}")])
            .await?;
        Ok(())
    }

    async fn open(&self, session: &str, in_tmux: bool) -> Result<Opening, MuxError> {
        Ok(self.opening(session, in_tmux))
    }
}

impl Tmux {
    /// Inside tmux, on the server nit uses, the session is switched to.
    /// Anywhere else it is attached to, which holds the terminal: inside
    /// another tmux server, that is a tmux inside a tmux.
    fn opening(&self, session: &str, in_tmux: bool) -> Opening {
        let target = format!("={session}");
        match &self.socket {
            None if in_tmux => Opening::new(&[PROGRAM, "switch-client", "-t", &target], false),
            None => Opening::new(&[PROGRAM, "attach-session", "-t", &target], true),
            Some(socket) => Opening::new(
                &[PROGRAM, "-L", socket, "attach-session", "-t", &target],
                true,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_tmux_a_session_is_switched_to_and_outside_attached() {
        let tmux = Tmux::new(None);
        assert_eq!(
            tmux.opening("nit-a", true),
            Opening::new(&["tmux", "switch-client", "-t", "=nit-a"], false)
        );
        assert_eq!(
            tmux.opening("nit-a", false),
            Opening::new(&["tmux", "attach-session", "-t", "=nit-a"], true)
        );
    }

    #[test]
    fn a_session_on_nit_s_own_tmux_server_is_always_attached() {
        // A client of the person's tmux can't switch to another server.
        let tmux = Tmux::new(Some("nit".to_string()));
        assert_eq!(
            tmux.opening("nit-a", true),
            Opening::new(
                &["tmux", "-L", "nit", "attach-session", "-t", "=nit-a"],
                true
            )
        );
    }

    #[test]
    fn a_label_becomes_a_name_tmux_wont_misread() {
        assert_eq!(session_name("nit-api", "fix/v1.2"), "nit-api-fix-v1-2");
        assert_eq!(session_name("a", "b:c"), "a-b-c");
    }
}
