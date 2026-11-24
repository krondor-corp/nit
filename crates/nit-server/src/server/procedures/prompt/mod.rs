//! System prompt procedures: reading and changing what nit tells every
//! worker's agent before its task.

pub mod get;
pub mod reset;
pub mod set;

use std::path::Path;

use nit_api::prompt::PromptInfo;

use super::revision::Revision;
use super::ProcedureError;
use crate::system_prompt::{SystemPrompt, SystemPromptError};

/// `prompt`, kept at `path`, as the wire gives it.
fn info(prompt: &SystemPrompt, path: &Path) -> PromptInfo {
    PromptInfo {
        revision: Revision::of(prompt.text()).to_string(),
        text: prompt.text().to_string(),
        shipped: prompt.is_shipped(),
        path: path.display().to_string(),
    }
}

impl From<SystemPromptError> for ProcedureError {
    fn from(e: SystemPromptError) -> Self {
        ProcedureError::failed(e)
    }
}
