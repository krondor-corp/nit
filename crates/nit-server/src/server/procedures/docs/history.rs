//! `doc_history` — every change to a document.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::docs::{DocHistoryOutput, DocVersion};

use super::{path, timestamp};
use crate::docs;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::docs::DocHistory;

#[async_trait]
impl Procedure for DocHistory {
    fn description() -> &'static str {
        "Lists every change to a shared-context document, newest first: version, who made it, \
         through what, and when. Works for a deleted document. Read an old version's content \
         with doc_cat and its `version`."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<DocHistoryOutput, ProcedureError> {
        let path = path(&self.path)?;
        let versions = docs::history(&ctx.state.db, ctx.workspace.id(), &path)
            .await?
            .into_iter()
            .map(|v| DocVersion {
                version: v.version,
                author: v.author,
                via: v.via,
                deleted: v.deleted,
                size: v.size,
                created_at: timestamp(&v.created_at),
            })
            .collect();
        Ok(DocHistoryOutput {
            path: path.to_string(),
            versions,
        })
    }
}
