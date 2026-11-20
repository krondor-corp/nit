//! tmux: a session per worker, named `<group>-<label>`.

use std::time::Duration;

use async_trait::async_trait;
use tokio::time::sleep;

use super::{run, Launch, Multiplexer, MuxError};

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

    async fn kill(&self, session: &str) -> Result<(), MuxError> {
        if !self.alive(session).await? {
            return Ok(());
        }
        self.tmux(&["kill-session", "-t", &format!("={session}")])
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_becomes_a_name_tmux_wont_misread() {
        assert_eq!(session_name("nit-api", "fix/v1.2"), "nit-api-fix-v1-2");
        assert_eq!(session_name("a", "b:c"), "a-b-c");
    }
}
