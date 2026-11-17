//! `nit docs edit PATH` — open the document in `$VISUAL` / `$EDITOR`, and
//! write back what was saved. A path with no document starts empty and is
//! created. The write names the version that was opened, so someone
//! else's change in the meantime is a refusal, not an overwrite.

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::{self, Command};

use clap::Args;
use nit_api::docs::{DocCat, DocWrite, DocWritten};

use crate::cli::client::ClientError;
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::op::{Op, Output};
use crate::cli::ui;

/// The server's code for a domain failure, such as "no document there".
const FAILED: i64 = -32000;

#[derive(Args)]
pub struct Edit {
    /// The document's path
    pub path: String,
}

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("could not use a temporary file for the editor: {0}")]
    Temp(#[source] io::Error),
    #[error("could not run the editor `{editor}`: {source}")]
    Editor {
        editor: String,
        #[source]
        source: io::Error,
    },
    #[error("the editor exited with {0}: nothing was saved")]
    EditorFailed(process::ExitStatus),
    /// The server refused the write (someone else changed the document
    /// first, say). What was typed is kept, not lost.
    #[error("the edit was not saved to the server; what you typed is in {}", saved.display())]
    Rejected {
        #[source]
        source: ClientError,
        saved: PathBuf,
    },
}

impl Op for Edit {
    type Output = Output<DocWritten>;
    type Error = EditError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, EditError> {
        let client = ctx.client()?;
        // What is there now: its content and version, or nothing (0).
        let (before, version) = match client.call(&DocCat {
            path: self.path.clone(),
            version: None,
        }) {
            Ok(doc) => (doc.content, doc.version),
            Err(ClientError::Rpc { code: FAILED, .. }) => {
                ui::progress(&format!("{} is new", self.path));
                (String::new(), 0)
            }
            Err(e) => return Err(e.into()),
        };

        // Keep the extension, so the editor highlights it as what it is.
        let name = self.path.rsplit('/').next().unwrap_or("document");
        let file = env::temp_dir().join(format!("nit-{}-{name}", process::id()));
        fs::write(&file, &before).map_err(EditError::Temp)?;
        let editor = env::var("VISUAL")
            .or_else(|_| env::var("EDITOR"))
            .unwrap_or_else(|_| "vi".to_string());
        // Through the shell, so an editor with arguments (`code --wait`) works.
        let status = Command::new("sh")
            .arg("-c")
            .arg(format!("{editor} \"$1\""))
            .arg("sh")
            .arg(&file)
            .status();
        let after = fs::read_to_string(&file);
        let status = match status {
            Ok(status) => status,
            Err(source) => {
                let _ = fs::remove_file(&file);
                return Err(EditError::Editor { editor, source });
            }
        };
        if !status.success() {
            let _ = fs::remove_file(&file);
            return Err(EditError::EditorFailed(status));
        }
        let after = after.map_err(EditError::Temp)?;

        match client.call(&DocWrite {
            path: self.path.clone(),
            content: after,
            tags: None,
            expect_version: Some(version),
        }) {
            Ok(written) => {
                let _ = fs::remove_file(&file);
                Ok(Output(written))
            }
            // Leave the file: it is the only copy of what was typed.
            Err(source) => Err(EditError::Rejected {
                source,
                saved: file,
            }),
        }
    }
}
