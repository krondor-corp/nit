use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;

#[function_component(NotFound)]
pub fn not_found() -> Html {
    html! {
        <section>
            <h1>{ "Nothing here" }</h1>
            <p><Link<Route> to={Route::Workers}>{ "Back to the workers" }</Link<Route>></p>
        </section>
    }
}
