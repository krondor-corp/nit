//! nit's web app: workers, their threads, and each thread as a
//! conversation you can carry on, over the daemon's procedures.
//!
//! Served by the daemon (`crates/nit-server/src/server/http/app.rs`) and
//! reached through `nit web`. `api` calls the daemon, `changes` hears
//! what changes in it, `live` reads again when it does, `pages` are what
//! the routes show.

mod api;
mod changes;
mod components;
mod live;
mod markdown;
mod pages;
mod routes;
mod status;
mod time;

use yew::prelude::*;
use yew_router::prelude::*;

use routes::{switch, Route};

#[function_component(App)]
fn app() -> Html {
    html! {
        <BrowserRouter>
            <header class="top">
                <Link<Route> to={Route::Workers} classes="top__brand">
                    <img src="/logo.svg" alt="" width="22" height="22" />
                    <span>{ "nit" }</span>
                </Link<Route>>
            </header>
            <main class="page">
                <Switch<Route> render={switch} />
            </main>
        </BrowserRouter>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    yew::Renderer::<App>::new().render();
}
