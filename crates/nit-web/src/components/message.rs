//! [`Message`] — one thing said in a thread, as a chat bubble: yours on
//! the right, the agent's, GitHub's, Linear's and nit's on the left.

use nit_api::threads::{Author, MessageInfo};
use yew::prelude::*;

use crate::markdown;
use crate::time;

#[derive(Properties, PartialEq)]
pub struct Props {
    pub message: MessageInfo,
    /// More for its head: which thread it is in, where that isn't plain.
    #[prop_or_default]
    pub children: Html,
}

#[function_component(Message)]
pub fn message(props: &Props) -> Html {
    let message = &props.message;
    let (side, who) = match message.author {
        Author::You => ("mine", "you".to_string()),
        Author::Agent => ("theirs", "agent".to_string()),
        Author::Nit => ("nit", "nit".to_string()),
        Author::Github => (
            "theirs",
            message
                .author_name
                .clone()
                .unwrap_or_else(|| "github".into()),
        ),
        Author::Linear => (
            "theirs",
            message
                .author_name
                .clone()
                .unwrap_or_else(|| "linear".into()),
        ),
    };
    let quote = message.quote.as_ref().map(|quote| {
        let place = match (&message.path, message.lines) {
            (Some(path), Some(lines)) => format!("{path}:{}-{}", lines.start, lines.end),
            (Some(path), None) => path.clone(),
            _ => String::new(),
        };
        html! {
            <figure class="quote">
                if !place.is_empty() { <figcaption class="mono small muted">{ place }</figcaption> }
                <pre><code>{ quote }</code></pre>
            </figure>
        }
    });
    let body = Html::from_html_unchecked(AttrValue::from(markdown::to_html(&message.body)));
    html! {
        <article class={classes!("message", side)}>
            <header class="message__head small">
                <span class="message__who">{ who }</span>
                <span class="muted">{ time::ago(&message.created_at) }</span>
                { props.children.clone() }
            </header>
            { for quote }
            <div class="message__body prose">{ body }</div>
        </article>
    }
}
