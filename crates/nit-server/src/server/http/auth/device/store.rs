//! In-memory store of pending device-login grants.
//!
//! Grants are short-lived (10 minutes) and ephemeral: the CLI requests a
//! code, the user approves it in a browser (which mints an API key), and
//! the CLI polls to collect the key. One server process only — more than
//! one would need this in the database.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rand::RngCore;

/// How long a device code is valid before it must be requested again.
pub const TTL_SECS: u64 = 600;
/// The polling cadence advertised to the CLI.
pub const POLL_INTERVAL_SECS: u64 = 2;

/// Unambiguous alphabet for the code a person reads (no 0/O/1/I).
const USER_CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Clone, Default)]
pub struct DeviceStore {
    grants: Arc<Mutex<HashMap<String, Grant>>>,
}

struct Grant {
    user_code: String,
    /// What the device called itself, for naming the key it gets.
    client: String,
    status: Status,
    expires_at: Instant,
}

enum Status {
    Pending,
    Approved(String),
}

/// What a CLI poll for a device code finds.
pub enum PollResult {
    Pending,
    Approved(String),
    /// An unknown or expired device code.
    Expired,
}

impl DeviceStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a pending grant for a device calling itself `client`;
    /// returns `(device_code, user_code)`.
    pub fn create(&self, client: &str) -> (String, String) {
        let device_code = random_hex(16);
        let user_code = random_user_code();
        let mut grants = self.grants.lock().unwrap();
        sweep(&mut grants);
        grants.insert(
            device_code.clone(),
            Grant {
                user_code: user_code.clone(),
                client: client.to_string(),
                status: Status::Pending,
                expires_at: Instant::now() + Duration::from_secs(TTL_SECS),
            },
        );
        (device_code, user_code)
    }

    /// What the device waiting on `user_code` called itself, while the
    /// grant is live and not yet approved.
    pub fn client(&self, user_code: &str) -> Option<String> {
        let wanted = normalize(user_code);
        let mut grants = self.grants.lock().unwrap();
        sweep(&mut grants);
        grants
            .values()
            .find(|g| normalize(&g.user_code) == wanted && matches!(g.status, Status::Pending))
            .map(|g| g.client.clone())
    }

    /// Approve the pending grant matching `user_code`, attaching the
    /// minted API key. `false` if no live pending grant matches.
    /// Case-insensitive; dashes and spaces are ignored, so it can be typed
    /// loosely.
    pub fn approve(&self, user_code: &str, api_key: String) -> bool {
        let wanted = normalize(user_code);
        let mut grants = self.grants.lock().unwrap();
        sweep(&mut grants);
        for grant in grants.values_mut() {
            if normalize(&grant.user_code) == wanted && matches!(grant.status, Status::Pending) {
                grant.status = Status::Approved(api_key);
                return true;
            }
        }
        false
    }

    /// Poll by device code. An approved grant is handed over once, then
    /// gone.
    pub fn poll(&self, device_code: &str) -> PollResult {
        let mut grants = self.grants.lock().unwrap();
        sweep(&mut grants);
        match grants.get(device_code).map(|g| &g.status) {
            None => PollResult::Expired,
            Some(Status::Pending) => PollResult::Pending,
            Some(Status::Approved(_)) => match grants.remove(device_code) {
                Some(Grant {
                    status: Status::Approved(token),
                    ..
                }) => PollResult::Approved(token),
                _ => PollResult::Expired,
            },
        }
    }
}

fn sweep(grants: &mut HashMap<String, Grant>) {
    let now = Instant::now();
    grants.retain(|_, g| g.expires_at > now);
}

fn normalize(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn random_user_code() -> String {
    let mut buf = [0u8; 8];
    rand::rng().fill_bytes(&mut buf);
    let chars: String = buf
        .iter()
        .map(|b| USER_CODE_ALPHABET[(*b as usize) % USER_CODE_ALPHABET.len()] as char)
        .collect();
    format!("{}-{}", &chars[..4], &chars[4..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grant_is_pending_until_approved_then_handed_over_once() {
        let store = DeviceStore::new();
        let (device_code, user_code) = store.create("laptop");
        assert!(matches!(store.poll(&device_code), PollResult::Pending));
        assert_eq!(store.client(&user_code).as_deref(), Some("laptop"));

        assert!(store.approve(&user_code, "nit_token".into()));
        assert!(matches!(store.poll(&device_code), PollResult::Approved(t) if t == "nit_token"));
        // The key is collected exactly once.
        assert!(matches!(store.poll(&device_code), PollResult::Expired));
    }

    #[test]
    fn the_code_can_be_typed_loosely() {
        let store = DeviceStore::new();
        let (_, user_code) = store.create("laptop");
        let loose = user_code.to_lowercase().replace('-', " ");
        assert!(store.approve(&loose, "nit_token".into()));
    }

    #[test]
    fn an_unknown_code_approves_nothing_and_a_grant_approves_once() {
        let store = DeviceStore::new();
        let (_, user_code) = store.create("laptop");
        assert!(!store.approve("ZZZZ-ZZZZ", "nit_token".into()));
        assert!(store.approve(&user_code, "first".into()));
        // A second approval can't swap the key under the device.
        assert!(!store.approve(&user_code, "second".into()));
        assert_eq!(store.client(&user_code), None);
    }

    #[test]
    fn an_unknown_device_code_is_expired() {
        assert!(matches!(
            DeviceStore::new().poll("nope"),
            PollResult::Expired
        ));
    }
}
