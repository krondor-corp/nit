//! The app's pages, by URL.

use yew::prelude::*;
use yew_router::prelude::*;

use crate::pages::{NotFound, Thread, Worker, Workers};

#[derive(Clone, Routable, PartialEq)]
pub enum Route {
    /// Every worker, by repo.
    #[at("/")]
    Workers,
    /// A thread, as a conversation.
    #[at("/t/:id")]
    Thread { id: String },
    /// A worker and its threads. Its branch may have slashes in it.
    #[at("/w/:repo/*branch")]
    Worker { repo: String, branch: String },
    #[not_found]
    #[at("/404")]
    NotFound,
}

pub fn switch(route: Route) -> Html {
    match route {
        Route::Workers => html! { <Workers /> },
        Route::Thread { id } => html! { <Thread {id} /> },
        Route::Worker { repo, branch } => html! { <Worker {repo} {branch} /> },
        Route::NotFound => html! { <NotFound /> },
    }
}
