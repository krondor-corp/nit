//! `config_get` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "config_get";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ConfigGet {}

impl Method for ConfigGet {
    const NAME: &'static str = NAME;
    type Output = ConfigGetOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigGetOutput {
    /// The file, on the daemon's machine.
    pub path: String,
    /// Its text; a commented starting point when there is no file yet.
    pub toml: String,
    /// Names what is on disk now. Give it back to config_set, and a
    /// change made in the meantime is refused, not overwritten.
    pub revision: String,
}
