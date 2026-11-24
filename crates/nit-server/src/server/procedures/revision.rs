//! [`Revision`] — what names a text, to tell whether it changed between
//! a read and the write that follows it.

use std::fmt;

use sha2::{Digest, Sha256};

/// A read gives one; the write that follows gives it back, and is
/// refused if the text is no longer the one that was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision(String);

impl Revision {
    /// The revision `text` is.
    pub fn of(text: &str) -> Self {
        let digest = Sha256::digest(text.as_bytes());
        Self(digest.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// Whether this is the revision a caller said it read.
    pub fn is(&self, claimed: &str) -> bool {
        self.0 == claimed
    }
}

impl fmt::Display for Revision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
