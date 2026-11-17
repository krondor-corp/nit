//! Small presentational pieces. No fetching, no routing: pages compose
//! these.

use yew::prelude::*;

/// What a notice is telling the user.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Info,
    Good,
    Bad,
}

/// A one-line message above a page's content.
#[derive(Clone, PartialEq)]
pub struct Notice {
    pub tone: Tone,
    pub text: String,
}

impl Notice {
    pub fn info(text: impl Into<String>) -> Self {
        Self {
            tone: Tone::Info,
            text: text.into(),
        }
    }

    pub fn good(text: impl Into<String>) -> Self {
        Self {
            tone: Tone::Good,
            text: text.into(),
        }
    }

    pub fn bad(text: impl Into<String>) -> Self {
        Self {
            tone: Tone::Bad,
            text: text.into(),
        }
    }
}

pub fn notice(notice: &Notice) -> Html {
    let class = match notice.tone {
        Tone::Info => "notice",
        Tone::Good => "notice notice--good",
        Tone::Bad => "notice notice--bad",
    };
    html! { <div {class}>{ notice.text.clone() }</div> }
}

/// Tags as small chips.
pub fn tags(tags: &[String]) -> Html {
    html! {
        <span class="tags">
            { for tags.iter().map(|tag| html! { <span class="tag">{ tag.clone() }</span> }) }
        </span>
    }
}

/// A labelled read-only value.
pub fn field(label: &str, value: &str) -> Html {
    html! {
        <div class="field">
            <label>{ label.to_string() }</label>
            <input type="text" readonly=true value={value.to_string()} />
        </div>
    }
}
