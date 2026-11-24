//! MCP server: an opt-in catalogue of procedures exposed to agents as
//! tools.
//!
//! There is one registry of procedures, all served raw over `/rpc`. A
//! procedure becomes an MCP *tool* only if its name is in this catalogue.
//! The server runs the procedure and renders the result as the MCP tool
//! envelope (`content` + `structuredContent` + `isError`).

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::server::http::jsonrpc::INVALID_PARAMS;
use crate::server::procedures::{Ctx, ProcedureError, ProcedureRegistry};

#[derive(Clone)]
pub struct McpServer {
    procedures: ProcedureRegistry,
    exposed: Arc<HashSet<&'static str>>,
}

impl McpServer {
    /// Expose `catalogue`, a chosen subset of `procedures`, as MCP tools.
    pub fn new(procedures: ProcedureRegistry, catalogue: &[&'static str]) -> Self {
        Self {
            procedures,
            exposed: Arc::new(catalogue.iter().copied().collect()),
        }
    }

    fn is_exposed(&self, name: &str) -> bool {
        self.exposed.contains(name)
    }

    /// Tool metadata for `tools/list`, limited to the catalogue.
    pub fn list(&self) -> Vec<Value> {
        self.procedures
            .list()
            .into_iter()
            .filter(|t| {
                t.get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|n| self.is_exposed(n))
            })
            .collect()
    }

    /// Run a catalogued tool → its MCP envelope, or a JSON-RPC
    /// `(code, message)`. A domain failure (`ProcedureError::Failed`) is an
    /// `isError: true` *result*, so the agent can read it and react; bad
    /// params and internal errors are JSON-RPC errors. A name outside the
    /// catalogue is an unknown tool, whether or not the procedure exists.
    pub async fn call(
        &self,
        name: &str,
        ctx: &Ctx<'_>,
        args: Value,
    ) -> Result<Value, (i32, String)> {
        let procedure = self
            .procedures
            .get(name)
            .filter(|_| self.is_exposed(name))
            .ok_or_else(|| (INVALID_PARAMS, format!("unknown tool: {name}")))?;

        match procedure.invoke(ctx, args).await {
            Ok(value) => {
                let text = serde_json::to_string(&value).unwrap_or_else(|_| value.to_string());
                Ok(json!({
                    "content": [{ "type": "text", "text": text }],
                    "structuredContent": value,
                    "isError": false,
                }))
            }
            Err(ProcedureError::Failed(msg)) => Ok(json!({
                "content": [{ "type": "text", "text": msg }],
                "isError": true,
            })),
            Err(e) => Err((e.code(), e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::procedures::registry;

    #[test]
    fn the_catalogue_filters_what_tools_list_shows() {
        let procedures = registry();

        // Only the opted-in names are advertised as tools.
        let server = McpServer::new(procedures.clone(), &["server_info"]);
        let names: Vec<String> = server
            .list()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, vec!["server_info"]);

        // An empty catalogue exposes nothing, though the procedures exist.
        let empty = McpServer::new(procedures, &[]);
        assert!(empty.list().is_empty());
    }
}
