//! Who may call. There are no user accounts: a nit serves the one OS
//! account it runs as. A caller is either that account, reaching the
//! server on its own machine, or the holder of an API key. The HTTP side
//! (how a request is told to be one or the other) is in
//! `server::http::auth`; nothing here knows about HTTP.

mod api_key;

pub use api_key::ApiKey;

/// Who is behind a call.
#[derive(Debug, Clone)]
pub enum Caller {
    /// The account nit runs as, on its own machine.
    Owner,
    /// Whoever holds this key: a worker's session, another machine.
    Key(ApiKey),
}

impl Caller {
    /// The key this caller holds, if it came with one.
    pub fn api_key(&self) -> Option<&ApiKey> {
        match self {
            Caller::Owner => None,
            Caller::Key(key) => Some(key),
        }
    }
}
