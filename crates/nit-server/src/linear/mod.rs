//! Linear: where issues live. nit reads them, and the documents they
//! link to, through connections the user has given it.
//!
//! Linear specifically: there is no provider layer between nit and its
//! API.
//!
//! * [`Connection`] is a key the user gave nit, by name. It is the
//!   model here, and opens a [`Linear`].
//! * [`Linear`] is Linear as one connection sees it: what nit asks it.
//! * [`Issue`], [`Comment`] and [`Document`] are what comes back, as nit uses them.
//! * [`client`] is the GraphQL underneath, ported from jig.

pub mod client;
mod comment;
mod document;
mod issue;
mod workspace;

pub use comment::Comment;
pub use document::{Document, DocumentSlug};
pub use issue::{Blocker, Issue, IssueFilter};
pub use workspace::{Account, Asked, Filed, IssueChange, Linear, NewIssue, News, ProfileError};
