//! Who may call. There are no user accounts and no keys to manage: a nit
//! serves the one OS account it runs as, over a socket only that account
//! can open. A caller is that account, or a worker's session, which the
//! daemon gave a token so that what it reports is known to be its own.

mod api_key;

pub use api_key::ApiKey;

/// Who is behind a call.
#[derive(Debug, Clone)]
pub enum Caller {
    /// The account nit runs as.
    Owner,
    /// A worker's session, calling with the token it was started with.
    Key(ApiKey),
}

impl Caller {
    /// The token this caller holds, if it came with one.
    pub fn api_key(&self) -> Option<&ApiKey> {
        match self {
            Caller::Owner => None,
            Caller::Key(key) => Some(key),
        }
    }
}
