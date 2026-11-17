//! `doc_write` — create a document, or replace its content.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::docs::DocWritten;

use super::{author, path, tags, written};
use crate::docs;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::docs::DocWrite;

#[async_trait]
impl Procedure for DocWrite {
    fn description() -> &'static str {
        "Creates a shared-context document at `path`, or replaces its whole content. Every \
         change is kept as a new version. Omit `tags` to keep the document's tags. Pass \
         `expect_version` (from doc_cat; 0 to require that nothing is there) to avoid \
         overwriting someone else's change. For a small change to a large document, prefer \
         doc_edit."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<DocWritten, ProcedureError> {
        let path = path(&self.path)?;
        let tags = self.tags.as_deref().map(tags).transpose()?;
        let done = docs::write(
            &ctx.state.db,
            ctx.workspace.id(),
            &path,
            &self.content,
            tags.as_deref(),
            self.expect_version,
            author(ctx),
        )
        .await?;
        Ok(written(&path, done))
    }
}
