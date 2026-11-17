//! The page shell: a header with the navigation, the workspace in use,
//! and who is signed in. Pages render only their content.

use web_sys::HtmlSelectElement;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;
use crate::session::use_session;

#[derive(Properties, PartialEq)]
pub struct ChromeProps {
    /// Which navigation entry is the current page.
    pub current: Route,
    /// Whether the content fills the window (the editor) or sits in a
    /// centered column.
    #[prop_or_default]
    pub wide: bool,
    pub children: Html,
}

#[function_component(Chrome)]
pub fn chrome(props: &ChromeProps) -> Html {
    let session = use_session();

    let nav = |to: Route, label: &str| {
        let active = to == props.current;
        html! {
            <Link<Route> {to} classes={classes!("nav__link", active.then_some("nav__link--active"))}>
                { label.to_string() }
            </Link<Route>>
        }
    };

    let on_workspace = {
        let set = session.set_workspace.clone();
        Callback::from(move |e: Event| {
            set.emit(e.target_unchecked_into::<HtmlSelectElement>().value());
        })
    };

    html! {
        <>
            <header class="header">
                <span class="header__brand">{ "nit" }</span>
                <nav class="nav">
                    { nav(Route::Docs, "Documents") }
                    { nav(Route::Settings, "Settings") }
                </nav>
                <span class="header__spacer"></span>
                // One workspace: say which. Several: let them switch.
                if session.me.workspaces.len() > 1 {
                    <select class="header__workspace" onchange={on_workspace} title="Workspace">
                        { for session.me.workspaces.iter().map(|w| html! {
                            <option value={w.slug.clone()} selected={w.slug == session.workspace}>
                                { w.name.clone() }
                            </option>
                        }) }
                    </select>
                } else {
                    <span class="muted" title="Workspace">{ session.workspace.clone() }</span>
                }
                <span class="muted">{ session.me.email.clone() }</span>
                // Sign-out is a POST, so a link elsewhere can't sign you out.
                <form method="post" action="/auth/logout" class="header__signout">
                    <button type="submit" class="btn btn--quiet">{ "Sign out" }</button>
                </form>
            </header>
            <main class={classes!("main", props.wide.then_some("main--wide"))}>
                { props.children.clone() }
            </main>
        </>
    }
}
