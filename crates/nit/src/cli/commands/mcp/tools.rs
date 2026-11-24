//! `nit mcp tools` — ask the server's MCP endpoint what tools it offers,
//! exactly as an agent connected there would.

use std::fmt;

use clap::Args;
use serde::Serialize;
use serde_json::{json, Value};

use crate::cli::client::ClientError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, ContextError, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Tools {}

#[derive(Debug, thiserror::Error)]
pub enum ToolsError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error(transparent)]
    Client(#[from] ClientError),
}

#[derive(Debug, Serialize)]
pub struct ToolList {
    tools: Vec<Value>,
}

impl Render for ToolList {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.tools.is_empty() {
            return write!(f, "the server offers no tools");
        }
        for (i, tool) in self.tools.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(
                f,
                "{}\n  {}",
                tool["name"].as_str().unwrap_or("?"),
                tool["description"].as_str().unwrap_or("")
            )?;
        }
        Ok(())
    }
}

impl Op for Tools {
    type Context = Ctx;
    type Error = ToolsError;
    type Output = Output<ToolList>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ToolsError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ToolsError> {
        let result = ctx.client.mcp("tools/list", json!({}))?;
        let tools = result["tools"]
            .as_array()
            .cloned()
            .ok_or(ClientError::Shape("tools"))?;
        Ok(Output(ToolList { tools }))
    }
}
