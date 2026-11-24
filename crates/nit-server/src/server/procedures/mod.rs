//! Procedures: the transport-neutral core of a callable operation.
//!
//! A procedure is a concrete struct with concrete input and output types
//! and a single `run`. It knows nothing about HTTP, JSON-RPC framing, or
//! MCP — it is just `params -> result`. Transports wrap it:
//!
//!   - `http::rpc` exposes procedures as plain JSON-RPC methods (raw result).
//!   - `http::mcp` wraps the catalogued ones as MCP tools (adding the
//!     `content` / `structuredContent` / `isError` envelope).
//!
//! The wire half of each procedure (its name, input and output) lives in
//! `nit-api` as a [`Method`]; the execution half is the [`Procedure`] impl
//! here, on the same input struct. One file per procedure, mirroring
//! `nit-api`'s layout.
//!
//! Object safety: [`Procedure`] has associated types, so it can't be a
//! trait object. The blanket [`ErasedProcedure`] impl erases the types to
//! `Value -> Value` so procedures can sit in a registry and be dispatched
//! by name.
//!
//! NOTE(canonical): a new capability for a client or an agent is a new
//! procedure registered in [`registry`] — never a bespoke endpoint.

pub mod agents;
pub mod auth;
pub mod briefing;
pub mod keys;
pub mod linear;
pub mod pickup;
pub mod repos;
pub mod server;
pub mod workers;
pub mod worktrees;

use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, SecondsFormat, Utc};
use schemars::JsonSchema;
use serde_json::{json, Map, Value};

pub use nit_api::Method;

use crate::auth::Caller;
use crate::state::AppState;

/// Per-call context: who is calling, and the shared state. Procedures
/// depend on this, not on the transport or its extractors.
pub struct Ctx<'a> {
    pub caller: &'a Caller,
    pub state: &'a AppState,
}

impl Ctx<'_> {
    /// Refuse anyone but the account nit runs as. `what` finishes "only
    /// the account nit runs as can …".
    pub fn owner_only(&self, what: &str) -> Result<(), ProcedureError> {
        match self.caller {
            Caller::Owner => Ok(()),
            Caller::Key(_) => Err(ProcedureError::Failed(format!(
                "only the account nit runs as can {what}"
            ))),
        }
    }
}

/// Error from a procedure. `code()` maps to JSON-RPC error codes at the
/// transport boundary; `Failed` covers domain failures (not found,
/// conflict, …) in the implementation-defined server-error range.
#[derive(Debug, thiserror::Error)]
pub enum ProcedureError {
    #[error("invalid params: {0}")]
    InvalidParams(String),
    #[error("{0}")]
    Failed(String),
    #[error("internal: {0}")]
    Internal(String),
}

impl ProcedureError {
    pub fn code(&self) -> i32 {
        match self {
            ProcedureError::InvalidParams(_) => -32602,
            ProcedureError::Failed(_) => -32000,
            ProcedureError::Internal(_) => -32603,
        }
    }
}

impl From<sqlx::Error> for ProcedureError {
    fn from(e: sqlx::Error) -> Self {
        ProcedureError::Internal(e.to_string())
    }
}

/// The JSON Schema of a procedure's typed output, for `outputSchema`.
pub fn schema_of<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or_else(|_| json!({}))
}

/// The JSON Schema of a procedure's input struct, for `inputSchema`. The
/// struct's doc comments become the field descriptions an agent reads.
pub fn input_schema_of<T: JsonSchema>() -> Value {
    schema_of::<T>()
}

/// A time as procedures give it: RFC 3339, to the second, in UTC.
pub fn timestamp(at: &DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// The input schema of a procedure that takes no params.
pub fn no_input() -> Value {
    json!({
        "type": "object",
        "properties": {},
        "additionalProperties": false,
    })
}

/// The server side of a wire [`Method`]: execution plus agent-facing
/// metadata, implemented directly on the op's input struct — the params
/// ARE the op, and `run(self, ctx)` consumes them.
#[async_trait]
pub trait Procedure: Method + 'static {
    /// What the procedure does, written for an agent choosing a tool.
    fn description() -> &'static str;
    fn input_schema() -> Value;
    fn output_schema() -> Option<Value> {
        Some(schema_of::<Self::Output>())
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<Self::Output, ProcedureError>;
}

/// Zero-sized adapter that lets a [`Procedure`] (whose instances are
/// per-call inputs) live behind `dyn ErasedProcedure` in the registry.
struct Shim<P>(PhantomData<fn() -> P>);

/// Object-safe view of a [`Procedure`]: untyped `Value -> Value`, so
/// procedures can be stored behind `dyn` and dispatched by name. Provided
/// for every `Procedure`; never implemented by hand.
#[async_trait]
pub trait ErasedProcedure: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn input_schema(&self) -> Value;
    fn output_schema(&self) -> Option<Value>;
    async fn invoke(&self, ctx: &Ctx<'_>, params: Value) -> Result<Value, ProcedureError>;
}

#[async_trait]
impl<P: Procedure> ErasedProcedure for Shim<P> {
    fn name(&self) -> &'static str {
        P::NAME
    }

    fn description(&self) -> &'static str {
        P::description()
    }

    fn input_schema(&self) -> Value {
        P::input_schema()
    }

    fn output_schema(&self) -> Option<Value> {
        P::output_schema()
    }

    async fn invoke(&self, ctx: &Ctx<'_>, params: Value) -> Result<Value, ProcedureError> {
        // Absent params arrive as null; coerce to `{}` so input structs
        // with no or only optional fields deserialize.
        let params = if params.is_null() {
            Value::Object(Map::new())
        } else {
            params
        };
        let input: P = serde_json::from_value(params)
            .map_err(|e| ProcedureError::InvalidParams(e.to_string()))?;
        let output = input.run(ctx).await?;
        serde_json::to_value(output).map_err(|e| ProcedureError::Internal(e.to_string()))
    }
}

/// Name-indexed catalog of procedures, shared by every transport.
#[derive(Default, Clone)]
pub struct ProcedureRegistry {
    procs: Arc<HashMap<&'static str, Arc<dyn ErasedProcedure>>>,
}

impl ProcedureRegistry {
    pub fn builder() -> ProcedureRegistryBuilder {
        ProcedureRegistryBuilder::default()
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn ErasedProcedure>> {
        self.procs.get(name).cloned()
    }

    /// Every procedure's name, sorted.
    pub fn names(&self) -> Vec<&'static str> {
        let mut names: Vec<_> = self.procs.keys().copied().collect();
        names.sort_unstable();
        names
    }

    /// Metadata for every procedure, sorted by name — `{name, description,
    /// inputSchema, outputSchema?}`. What transports advertise.
    pub fn list(&self) -> Vec<Value> {
        let mut entries: Vec<_> = self.procs.values().collect();
        entries.sort_by_key(|p| p.name());
        entries
            .into_iter()
            .map(|p| {
                let mut spec = json!({
                    "name": p.name(),
                    "description": p.description(),
                    "inputSchema": p.input_schema(),
                });
                if let Some(output) = p.output_schema() {
                    spec["outputSchema"] = output;
                }
                spec
            })
            .collect()
    }
}

/// The canonical set of procedures, registered once. Both transports build
/// on it: `/rpc` over the registry directly, `/mcp` over the catalogued
/// subset.
pub fn registry() -> ProcedureRegistry {
    ProcedureRegistry::builder()
        .with::<auth::whoami::WhoAmI>()
        .with::<server::info::ServerInfo>()
        .with::<server::stop::ServerStop>()
        .with::<agents::ls::AgentLs>()
        .with::<agents::config_get::ConfigGet>()
        .with::<agents::config_set::ConfigSet>()
        .with::<agents::hooks::AgentHooks>()
        .with::<briefing::get::BriefingGet>()
        .with::<briefing::set::BriefingSet>()
        .with::<briefing::reset::BriefingReset>()
        .with::<keys::create::KeyCreate>()
        .with::<keys::ls::KeyLs>()
        .with::<keys::revoke::KeyRevoke>()
        .with::<linear::connect::LinearConnect>()
        .with::<linear::connections::LinearLs>()
        .with::<linear::disconnect::LinearDisconnect>()
        .with::<linear::issue_get::IssueGet>()
        .with::<linear::issue_ls::IssueLs>()
        .with::<pickup::ls::PickupLs>()
        .with::<pickup::run::PickupRun>()
        .with::<repos::add::RepoAdd>()
        .with::<repos::ls::RepoLs>()
        .with::<repos::rm::RepoRm>()
        .with::<workers::spawn::WorkerSpawn>()
        .with::<worktrees::create::WorktreeCreate>()
        .with::<worktrees::ls::WorktreeLs>()
        .with::<worktrees::rm::WorktreeRm>()
        .with::<workers::send::WorkerSend>()
        .with::<workers::report::WorkerReport>()
        .build()
}

#[derive(Default)]
pub struct ProcedureRegistryBuilder {
    procs: HashMap<&'static str, Arc<dyn ErasedProcedure>>,
}

impl ProcedureRegistryBuilder {
    pub fn with<P: Procedure>(mut self) -> Self {
        self.procs.insert(
            P::NAME,
            Arc::new(Shim::<P>(PhantomData)) as Arc<dyn ErasedProcedure>,
        );
        self
    }

    pub fn build(self) -> ProcedureRegistry {
        ProcedureRegistry {
            procs: Arc::new(self.procs),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::procedures::auth::whoami::WhoAmI;
    use crate::state::MCP_CATALOGUE;

    #[test]
    fn error_codes_map_to_jsonrpc() {
        assert_eq!(ProcedureError::InvalidParams("x".into()).code(), -32602);
        assert_eq!(ProcedureError::Failed("x".into()).code(), -32000);
        assert_eq!(ProcedureError::Internal("x".into()).code(), -32603);
    }

    #[test]
    fn the_registry_lists_each_procedure_s_metadata() {
        let registry = ProcedureRegistry::builder().with::<WhoAmI>().build();
        let list = registry.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["name"], "whoami");
        assert_eq!(list[0]["inputSchema"]["type"], "object");
        assert!(list[0]["outputSchema"].is_object());
        assert!(registry.get("whoami").is_some());
        assert!(registry.get("nope").is_none());
    }

    #[test]
    fn every_catalogued_tool_is_a_registered_procedure() {
        // A typo in the catalogue would silently hide a tool.
        let registry = registry();
        for name in MCP_CATALOGUE {
            assert!(registry.get(name).is_some(), "{name} is not registered");
        }
    }
}
