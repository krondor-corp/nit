//! [`Composer`] — writing the next message: a box, and Send (or
//! Ctrl/⌘-Enter). The page says what sending does.

use wasm_bindgen::JsCast;
use web_sys::{HtmlTextAreaElement, KeyboardEvent};
use yew::prelude::*;

#[derive(Properties, PartialEq)]
pub struct Props {
    /// What to say in the empty box.
    pub placeholder: AttrValue,
    /// The button's word.
    #[prop_or(AttrValue::Static("Send"))]
    pub action: AttrValue,
    /// Whether a send is under way: the box waits for it.
    pub busy: bool,
    /// Sent with the text; the box empties when `busy` ends.
    pub on_send: Callback<String>,
}

#[function_component(Composer)]
pub fn composer(props: &Props) -> Html {
    let text = use_state(String::new);
    let was_busy = use_mut_ref(|| false);
    // A send that finished: the box starts again.
    if *was_busy.borrow() && !props.busy {
        text.set(String::new());
    }
    *was_busy.borrow_mut() = props.busy;

    let send = {
        let (text, on_send) = (text.clone(), props.on_send.clone());
        Callback::from(move |_: ()| {
            let body = text.trim().to_string();
            if !body.is_empty() {
                on_send.emit(body);
            }
        })
    };
    let oninput = {
        let text = text.clone();
        Callback::from(move |event: InputEvent| {
            if let Some(area) = event
                .target()
                .and_then(|t| t.dyn_into::<HtmlTextAreaElement>().ok())
            {
                text.set(area.value());
            }
        })
    };
    let onkeydown = {
        let send = send.clone();
        Callback::from(move |event: KeyboardEvent| {
            if event.key() == "Enter" && (event.ctrl_key() || event.meta_key()) {
                event.prevent_default();
                send.emit(());
            }
        })
    };
    let onclick = Callback::from(move |_: MouseEvent| send.emit(()));
    html! {
        <div class="composer">
            <textarea
                value={(*text).clone()}
                placeholder={props.placeholder.clone()}
                disabled={props.busy}
                rows="3"
                {oninput}
                {onkeydown}
            />
            <div class="composer__bar">
                <span class="muted small">{ "Markdown · Ctrl-Enter sends" }</span>
                <button class="button" disabled={props.busy || text.trim().is_empty()} {onclick}>
                    { if props.busy { "Sending…".into() } else { props.action.clone() } }
                </button>
            </div>
        </div>
    }
}
