//! Briefing procedures: reading and changing what nit tells every
//! worker's agent before its task.

pub mod get;
pub mod reset;
pub mod set;

use std::path::Path;

use sha2::{Digest, Sha256};

use nit_api::briefing::BriefingInfo;

use super::ProcedureError;
use crate::briefing::{self, BriefingError, DEFAULT};

/// What names a text, to tell whether it changed.
fn revision(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The briefing in force, as the procedures give it.
fn current(path: &Path) -> Result<BriefingInfo, ProcedureError> {
    let own = briefing::read(path)?;
    let shipped = own.is_none();
    let text = own.unwrap_or_else(|| DEFAULT.to_string());
    Ok(BriefingInfo {
        revision: revision(&text),
        text,
        shipped,
        path: path.display().to_string(),
    })
}

impl From<BriefingError> for ProcedureError {
    fn from(e: BriefingError) -> Self {
        ProcedureError::Failed(e.to_string())
    }
}
