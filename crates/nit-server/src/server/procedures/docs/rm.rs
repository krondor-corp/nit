//! `doc_rm` — delete a document, keeping its history.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::docs::DocRmOutput;

use super::{author, path};
use crate::docs;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::docs::DocRm;

#[async_trait]
impl Procedure for DocRm {
    fn description() -> &'static str {
        "Deletes a shared-context document. Its history is kept (see doc_history), and writing \
         to the path again brings it back as the next version."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<DocRmOutput, ProcedureError> {
        let path = path(&self.path)?;
        let version = docs::remove(
            &ctx.state.db,
            ctx.workspace.id(),
            &path,
            self.expect_version,
            author(ctx),
        )
        .await?;
        Ok(DocRmOutput {
            path: path.to_string(),
            version,
        })
    }
}
