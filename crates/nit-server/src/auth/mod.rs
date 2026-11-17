//! Accounts: users, the keys that act for them, and which login provider
//! an account belongs to. The HTTP side (extractors, login flows) is in
//! `server::http::auth`; nothing here knows about HTTP.

mod api_key;
mod provider;
mod user;

pub use api_key::ApiKey;
pub use provider::ProviderKind;
pub use user::User;
