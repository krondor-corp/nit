//! System prompt procedures: reading and changing what nit tells every
//! worker's agent before its task.

pub mod get;
pub mod reset;
pub mod set;

use std::path::Path;

use sha2::{Digest, Sha256};

use nit_api::prompt::PromptInfo;

use super::ProcedureError;
use crate::system_prompt::{self, PromptError, DEFAULT};

/// What names a text, to tell whether it changed.
fn revision(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The system prompt in force, as the procedures give it.
fn current(path: &Path) -> Result<PromptInfo, ProcedureError> {
    let own = system_prompt::read(path)?;
    let shipped = own.is_none();
    let text = own.unwrap_or_else(|| DEFAULT.to_string());
    Ok(PromptInfo {
        revision: revision(&text),
        text,
        shipped,
        path: path.display().to_string(),
    })
}

impl From<PromptError> for ProcedureError {
    fn from(e: PromptError) -> Self {
        ProcedureError::Failed(e.to_string())
    }
}
