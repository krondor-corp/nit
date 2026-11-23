//! Opening a file in the person's editor.

use std::env;
use std::io;
use std::path::Path;
use std::process::{self, Command};

#[derive(Debug, thiserror::Error)]
pub enum EditorError {
    #[error("could not run the editor `{editor}`: {source}")]
    Run {
        editor: String,
        #[source]
        source: io::Error,
    },
    #[error("the editor exited with {0}: nothing was saved")]
    Failed(process::ExitStatus),
}

/// NOTE(canonical): open `file` in `$VISUAL`, else `$EDITOR`, else `vi`,
/// and wait for it to close.
pub fn open(file: &Path) -> Result<(), EditorError> {
    let editor = env::var("VISUAL")
        .or_else(|_| env::var("EDITOR"))
        .unwrap_or_else(|_| "vi".to_string());
    // Through the shell, so an editor with arguments (`code --wait`) works.
    let status = Command::new("sh")
        .arg("-c")
        .arg(format!("{editor} \"$1\""))
        .arg("sh")
        .arg(file)
        .status()
        .map_err(|source| EditorError::Run { editor, source })?;
    if status.success() {
        Ok(())
    } else {
        Err(EditorError::Failed(status))
    }
}
