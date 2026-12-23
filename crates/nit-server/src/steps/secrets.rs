//! [`Secrets`] — the values the daemon knows are secret, taken out of
//! what it keeps of a step: the key it put in a worker's environment,
//! and the Linear keys.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::fs;

use crate::state::AppState;
use crate::worktrees::Worktree;

/// What a secret is replaced by.
pub const SCRUBBED: &str = "[scrubbed by nit]";

/// Shorter than this is not taken for a secret: it would take ordinary
/// words out with it.
const SHORTEST: usize = 8;

/// The values to take out.
#[derive(Debug, Clone, Default)]
pub struct Secrets(Vec<String>);

impl Secrets {
    /// `values`, as secrets: those too short to be one are left out.
    pub fn new(values: impl IntoIterator<Item = String>) -> Self {
        let mut values: Vec<String> = values
            .into_iter()
            .map(|v| v.trim().to_string())
            .filter(|v| v.len() >= SHORTEST)
            .collect();
        // The longest first, so one that contains another goes whole.
        values.sort_by_key(|v| Reverse(v.len()));
        values.dedup();
        Self(values)
    }

    /// The secrets the daemon knows of for `worker`: its harness's key,
    /// as its environment file has it, and every profile's Linear key and
    /// Telegram bot token. One that
    /// can't be read now is not known.
    pub async fn known(worker: &Worktree, state: &AppState) -> Self {
        let mut values = Vec::new();
        if let Some(run) = worker.run() {
            if let Ok(Some((_, key))) = run.harness().key() {
                values.push(key);
            }
        }
        if let Ok(config) = state.config().await {
            let keys = config.profiles().iter().map(|p| p.key_file());
            let tokens = config
                .homes()
                .filter_map(|(_, home)| Some(home.telegram()?.token_file()));
            values.extend(
                keys.chain(tokens)
                    .filter_map(|file| fs::read_to_string(file).ok()),
            );
        }
        Self::new(values)
    }

    /// `text` with every secret in it replaced.
    pub fn scrub<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let mut text = Cow::Borrowed(text);
        for secret in &self.0 {
            if text.contains(secret.as_str()) {
                text = Cow::Owned(text.replace(secret.as_str(), SCRUBBED));
            }
        }
        text
    }

    /// JSON text with every secret in it replaced, as written plainly or
    /// as JSON escapes it in a string. What is left is still JSON: a
    /// secret is replaced inside the string it was in, by words that need
    /// no escaping.
    pub fn scrub_json<'a>(&self, json: &'a str) -> Cow<'a, str> {
        let mut json = self.scrub(json);
        for secret in &self.0 {
            // A JSON string, quotes and all: what is between them.
            let quoted = serde_json::to_string(secret).unwrap_or_default();
            let escaped = &quoted[1..quoted.len() - 1];
            if escaped != secret && json.contains(escaped) {
                json = Cow::Owned(json.replace(escaped, SCRUBBED));
            }
        }
        json
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    #[test]
    fn a_secret_is_taken_out_wherever_it_is_and_the_json_still_reads() {
        let secrets = Secrets::new(["lin_api_abcdef123".to_string(), "short".into()]);
        let output = json!({ "stdout": "LINEAR_API_KEY=lin_api_abcdef123\nshort" });
        let kept = secrets.scrub_json(&output.to_string()).into_owned();
        let kept: Value = serde_json::from_str(&kept).unwrap();
        assert_eq!(kept["stdout"], format!("LINEAR_API_KEY={SCRUBBED}\nshort"));
    }

    #[test]
    fn a_secret_json_would_escape_is_found_escaped() {
        let secrets = Secrets::new(["sk\"quoted\\key".to_string()]);
        let input = json!({ "command": "echo sk\"quoted\\key" });
        let kept = secrets.scrub_json(&input.to_string()).into_owned();
        let kept: Value = serde_json::from_str(&kept).unwrap();
        assert_eq!(kept["command"], format!("echo {SCRUBBED}"));
    }
}
