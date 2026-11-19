//! Who may call: API keys. There are no user accounts — a key acts in a
//! workspace, and whoever holds it is trusted there. The HTTP side (the
//! [`Caller`](crate::server::http::auth::Caller) extractor) is in
//! `server::http::auth`; nothing here knows about HTTP.

mod api_key;

pub use api_key::ApiKey;
