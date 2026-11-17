//! Any URL that isn't a page.

use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;

#[function_component(NotFound)]
pub fn not_found() -> Html {
    html! {
        <>
            <h1>{ "Not found" }</h1>
            <p class="muted">{ "There is nothing at this address." }</p>
            <p><Link<Route> to={Route::Docs}>{ "Go to documents" }</Link<Route>></p>
        </>
    }
}
