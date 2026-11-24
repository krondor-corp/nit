//! Linear: where issues live. nit reads them, and the documents they
//! link to, through connections the account has given it.
//!
//! Linear specifically: there is no provider layer between nit and its
//! API.
//!
//! * [`Connection`] is a key the account gave nit, by name. It is the
//!   model here, and opens a [`Linear`].
//! * [`Linear`] is Linear as one connection sees it: what nit asks it.
//! * [`Issue`] and [`Document`] are what comes back, as nit uses them.
//! * [`client`] is the GraphQL underneath, ported from jig.

pub mod client;
mod connection;
mod document;
mod issue;
#[allow(clippy::module_inception)]
mod linear;

pub use connection::{Connection, ConnectionError};
pub use document::{Document, DocumentSlug};
pub use issue::{Blocker, Issue, IssueFilter};
pub use linear::{Account, Linear};
