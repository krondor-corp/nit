//! Key procedures: minting, listing and revoking the API keys that
//! callers other than the account use. Only the account may.

pub mod create;
pub mod ls;
pub mod revoke;

use nit_api::keys::KeyInfo;

use super::{timestamp, ProcedureError};
use crate::admin::AdminError;
use crate::auth::ApiKey;

fn info(key: &ApiKey) -> KeyInfo {
    KeyInfo {
        name: key.name().to_string(),
        prefix: key.prefix().to_string(),
        created_at: timestamp(key.created_at()),
        last_used_at: key.last_used_at().map(timestamp),
        revoked_at: key.revoked_at().map(timestamp),
    }
}

impl From<AdminError> for ProcedureError {
    fn from(e: AdminError) -> Self {
        match e {
            AdminError::Database(e) => ProcedureError::Internal(e.to_string()),
            other => ProcedureError::Failed(other.to_string()),
        }
    }
}
