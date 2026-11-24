//! The person's editor: opening a file in it, and [`Draft`], the round
//! trip every `edit` command makes.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

#[derive(Debug, thiserror::Error)]
pub enum EditorError {
    #[error("could not run the editor `{editor}`: {error}")]
    Run { editor: String, error: io::Error },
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
        .map_err(|error| EditorError::Run { editor, error })?;
    if status.success() {
        Ok(())
    } else {
        Err(EditorError::Failed(status))
    }
}

/// Text being edited: a temporary file that was opened in the editor.
///
/// It is kept until the edit is known to have been saved where it
/// belongs: when a save is refused, the file is the only copy of what
/// was typed, and [`Draft::path`] says where it is.
pub struct Draft {
    file: PathBuf,
    /// What the editor left in the file.
    text: String,
}

#[derive(Debug, thiserror::Error)]
pub enum DraftError {
    #[error("could not use a temporary file for the editor: {0}")]
    Temp(#[from] io::Error),
    #[error(transparent)]
    Editor(#[from] EditorError),
}

impl Draft {
    /// Open `text` in the editor, as a file called `name` (its extension
    /// is what the editor highlights it by), and wait for it to close.
    pub fn edit(name: &str, text: &str) -> Result<Self, DraftError> {
        let file = env::temp_dir().join(format!("nit-{}-{name}", process::id()));
        fs::write(&file, text)?;
        if let Err(e) = open(&file) {
            let _ = fs::remove_file(&file);
            return Err(e.into());
        }
        let text = fs::read_to_string(&file)?;
        Ok(Self { file, text })
    }

    /// What was saved in the editor.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Where the draft is, for telling the person when it is all that is
    /// left of what they typed.
    pub fn path(&self) -> &Path {
        &self.file
    }

    /// The edit is saved where it belongs, or there was nothing to save.
    pub fn discard(self) {
        let _ = fs::remove_file(&self.file);
    }
}
