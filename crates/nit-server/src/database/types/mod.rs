//! Column types: how a model's fields go to and from SQLite.
//!
//! One file per type. A model stores these privately and hands out the
//! value inside through its getters.

mod db_text;
mod db_uuid;

pub use db_text::DbText;
pub use db_uuid::DbUuid;
