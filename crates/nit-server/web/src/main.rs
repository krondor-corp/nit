//! The nit web client.
//!
//! A Rust/WASM app over the server's procedures: the same `nit-api`
//! contract the CLI calls, over `/rpc`, authenticated by the session
//! cookie. The server owns sign-in (its `/auth/*` pages) and only serves
//! this app to a signed-in user.
//!
//! Structure: `api/` (the typed client) · `util/` (helpers) ·
//! `components/` (presentational pieces) · `layouts/` (page shells) ·
//! `pages/` (route targets) · `routes.rs` (URL → page) · `session.rs`
//! (who is signed in, and the workspace in use). `main.rs` only loads the
//! user and mounts the router.

mod api;
mod components;
mod layouts;
mod pages;
mod routes;
mod session;
mod util;

use nit_api::auth::{WhoAmI, WhoAmIOutput};
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;
use yew_router::prelude::*;

use api::ApiError;
use routes::{switch, Route};
use session::Session;

/// Where the signed-in user is in loading.
#[derive(Clone, PartialEq)]
enum Loaded {
    Loading,
    /// The session ran out: off to sign in, and back here.
    SignedOut,
    Failed(String),
    Ready(WhoAmIOutput),
}

#[function_component(App)]
fn app() -> Html {
    let loaded = use_state(|| Loaded::Loading);
    // The workspace in use: what was chosen last time, if still a member.
    let workspace = use_state(String::new);

    {
        let loaded = loaded.clone();
        let workspace = workspace.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match api::call(None, &WhoAmI {}).await {
                    Ok(me) => {
                        workspace.set(session::starting_workspace(&me));
                        loaded.set(Loaded::Ready(me));
                    }
                    Err(ApiError::Unauthorized) => loaded.set(Loaded::SignedOut),
                    Err(e) => loaded.set(Loaded::Failed(e.to_string())),
                }
            });
            || ()
        });
    }

    let me = match &*loaded {
        Loaded::Loading => return html! { <p class="center muted">{ "Loading\u{2026}" }</p> },
        Loaded::SignedOut => {
            util::go_sign_in();
            return html! {};
        }
        Loaded::Failed(why) => {
            return html! {
                <div class="center">
                    <p class="error">{ format!("Could not reach the server: {why}") }</p>
                    <p><a href="/">{ "Try again" }</a></p>
                </div>
            };
        }
        Loaded::Ready(me) => me.clone(),
    };

    let set_workspace = {
        let workspace = workspace.clone();
        Callback::from(move |slug: String| {
            session::remember_workspace(&slug);
            workspace.set(slug);
        })
    };
    let session = Session {
        me,
        workspace: (*workspace).clone(),
        set_workspace,
    };

    html! {
        <ContextProvider<Session> context={session}>
            <BrowserRouter>
                <Switch<Route> render={switch} />
            </BrowserRouter>
        </ContextProvider<Session>>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    yew::Renderer::<App>::new().render();
}
