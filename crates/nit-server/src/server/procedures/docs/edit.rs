//! `doc_edit` — replace one piece of a document.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::docs::DocWritten;

use super::{author, path, written};
use crate::docs;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::docs::DocEdit;

#[async_trait]
impl Procedure for DocEdit {
    fn description() -> &'static str {
        "Replaces one piece of a shared-context document: the exact text `old` with `new`. \
         `old` must appear exactly once — include enough surrounding text to make it unique. \
         The change is kept as a new version."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<DocWritten, ProcedureError> {
        let path = path(&self.path)?;
        let done = docs::edit(
            &ctx.state.db,
            ctx.workspace.id(),
            &path,
            &self.old,
            &self.new,
            self.expect_version,
            author(ctx),
        )
        .await?;
        Ok(written(&path, done))
    }
}
