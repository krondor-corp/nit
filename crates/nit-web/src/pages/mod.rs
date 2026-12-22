//! One page per route.

mod not_found;
mod thread;
mod timeline;
mod worker;
mod workers;

pub use not_found::NotFound;
pub use thread::Thread;
pub use worker::Worker;
pub use workers::Workers;

use yew::prelude::*;

use crate::api::ApiError;

/// What a page says while it has nothing, or when reading it failed.
pub fn state_line(error: &Option<ApiError>, loaded: bool) -> Html {
    match (error, loaded) {
        (Some(error), _) => html! { <p class="notice notice--bad">{ error.to_string() }</p> },
        (None, false) => html! { <p class="muted">{ "Loading…" }</p> },
        (None, true) => html! {},
    }
}
