//! `doc_ls` — what documents the workspace has.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::docs::{DocLsOutput, DocSummary};

use super::{tags, timestamp};
use crate::docs;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::docs::DocLs;

#[async_trait]
impl Procedure for DocLs {
    fn description() -> &'static str {
        "Lists the workspace's shared-context documents (skills, docs, roadmaps): each one's \
         path, tags, version and size, sorted by path. Filter by folder with `prefix` and by \
         `tags` (a document must carry all of them). Use doc_cat to read one."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<DocLsOutput, ProcedureError> {
        let tags = tags(&self.tags)?;
        let documents = docs::list(
            &ctx.state.db,
            ctx.workspace.id(),
            self.prefix.as_deref(),
            &tags,
        )
        .await?
        .into_iter()
        .map(|doc| DocSummary {
            path: doc.path,
            tags: doc.tags,
            version: doc.version,
            size: doc.size,
            updated_at: timestamp(&doc.updated_at),
        })
        .collect();
        Ok(DocLsOutput { documents })
    }
}
