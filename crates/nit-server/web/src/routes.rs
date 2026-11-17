//! URL routes → pages. Each page is wrapped in its layout here; pages
//! render only their content.

use yew::prelude::*;
use yew_router::history::{BrowserHistory, History};
use yew_router::prelude::*;

use crate::layouts::Chrome;
use crate::pages;

#[derive(Clone, Routable, PartialEq)]
pub enum Route {
    #[at("/")]
    Home,
    #[at("/docs")]
    Docs,
    /// A document, by its path: `/docs/skills/rust/errors.md`.
    #[at("/docs/*path")]
    Doc { path: String },
    #[at("/settings")]
    Settings,
    #[not_found]
    #[at("/404")]
    NotFound,
}

/// The address of the document at `path`: `/docs/skills/rust/errors.md`.
///
/// Built by hand because the router percent-encodes the `/` inside a
/// wildcard segment (`/docs/skills%2Frust%2Ferrors.md`). That still routes,
/// but it isn't the address a person would type or share.
pub fn doc_href(path: &str) -> String {
    let segments: Vec<String> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(|segment| String::from(js_sys::encode_uri_component(segment)))
        .collect();
    format!("/docs/{}", segments.join("/"))
}

/// Go to the document at `path`, as a client-side navigation.
pub fn open_doc(path: &str) {
    BrowserHistory::new().push(doc_href(path));
}

/// A link to a document. A plain click navigates in the app; a modified
/// one (new tab, new window) is left to the browser.
#[derive(Properties, PartialEq)]
pub struct DocLinkProps {
    pub path: String,
    #[prop_or_default]
    pub classes: Classes,
    pub children: Html,
}

#[function_component(DocLink)]
pub fn doc_link(props: &DocLinkProps) -> Html {
    let onclick = {
        let path = props.path.clone();
        Callback::from(move |e: MouseEvent| {
            if e.ctrl_key() || e.meta_key() || e.shift_key() || e.button() != 0 {
                return;
            }
            e.prevent_default();
            open_doc(&path);
        })
    };
    html! {
        <a href={doc_href(&props.path)} class={props.classes.clone()} {onclick}>
            { props.children.clone() }
        </a>
    }
}

pub fn switch(route: Route) -> Html {
    match route {
        Route::Home => html! { <Redirect<Route> to={Route::Docs} /> },
        Route::Docs => html! {
            <Chrome current={Route::Docs} wide=true>
                <pages::docs::Docs />
            </Chrome>
        },
        Route::Doc { path } => html! {
            <Chrome current={Route::Docs} wide=true>
                <pages::docs::Docs path={path} />
            </Chrome>
        },
        Route::Settings => html! {
            <Chrome current={Route::Settings}>
                <pages::settings::Settings />
            </Chrome>
        },
        Route::NotFound => html! {
            <Chrome current={Route::NotFound}>
                <pages::not_found::NotFound />
            </Chrome>
        },
    }
}
