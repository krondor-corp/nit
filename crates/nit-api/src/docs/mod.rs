//! Document wire contracts: a workspace's shared context — skills, docs,
//! roadmaps — as versioned text at paths.

pub mod cat;
pub mod edit;
pub mod history;
pub mod ls;
pub mod rm;
pub mod write;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use cat::{DocCat, DocCatOutput};
pub use edit::DocEdit;
pub use history::{DocHistory, DocHistoryOutput, DocVersion};
pub use ls::{DocLs, DocLsOutput, DocSummary};
pub use rm::{DocRm, DocRmOutput};
pub use write::DocWrite;

/// What a write or an edit did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocWritten {
    pub path: String,
    /// The document's version after the call.
    pub version: i64,
    /// False when the document was already exactly that: no version made.
    pub changed: bool,
    /// True when there was no document at the path before.
    pub created: bool,
}
