//! Who is signed in, and which of their workspaces the app is working in.
//!
//! A browser session can act in any workspace its user belongs to; every
//! call names the one in use (`x-nit-workspace`). The choice is kept in
//! `localStorage`, so it survives a reload.

use nit_api::auth::WhoAmIOutput;
use yew::prelude::*;

use crate::util;

/// The `localStorage` key for the workspace last chosen.
const WORKSPACE_KEY: &str = "nit:workspace";

/// Provided to every page by `main.rs`.
#[derive(Clone, PartialEq)]
pub struct Session {
    pub me: WhoAmIOutput,
    /// The slug of the workspace in use.
    pub workspace: String,
    /// Switch workspace.
    pub set_workspace: Callback<String>,
}

/// The session, in a page or component under the app.
#[hook]
pub fn use_session() -> Session {
    use_context::<Session>().expect("a page is always under the session provider")
}

/// The workspace to start in: the one chosen last time if the user still
/// belongs to it, else the one the server defaults to.
pub fn starting_workspace(me: &WhoAmIOutput) -> String {
    util::local_storage()
        .and_then(|storage| storage.get_item(WORKSPACE_KEY).ok().flatten())
        .filter(|slug| me.workspaces.iter().any(|w| &w.slug == slug))
        .unwrap_or_else(|| me.workspace.clone())
}

pub fn remember_workspace(slug: &str) {
    if let Some(storage) = util::local_storage() {
        let _ = storage.set_item(WORKSPACE_KEY, slug);
    }
}
