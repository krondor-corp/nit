//! `doc_cat` — read a document, now or as it was.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::docs::DocCatOutput;

use super::{path, timestamp};
use crate::docs;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::docs::DocCat;

#[async_trait]
impl Procedure for DocCat {
    fn description() -> &'static str {
        "Reads a shared-context document: its content, tags and version. Pass `version` for an \
         earlier one. To change it afterwards, pass the returned `version` as `expect_version` \
         to doc_write or doc_edit, so a change made in between is not overwritten."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<DocCatOutput, ProcedureError> {
        let path = path(&self.path)?;
        let doc = docs::read(&ctx.state.db, ctx.workspace.id(), &path, self.version).await?;
        Ok(DocCatOutput {
            path: doc.path,
            content: doc.content,
            tags: doc.tags,
            version: doc.version,
            updated_at: timestamp(&doc.updated_at),
        })
    }
}
