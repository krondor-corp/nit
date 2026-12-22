//! A thread, as a conversation: everything said in it, and the next
//! message. Opening it marks it seen, as the TUI does.

use nit_api::events::Change;
use nit_api::threads::{ThreadGet, ThreadInfo, ThreadSay, ThreadSeen, ThreadState};
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;
use yew_router::prelude::*;

use super::state_line;
use crate::api::{call, ApiError};
use crate::components::composer::Composer;
use crate::components::message::Message;
use crate::live::use_live;
use crate::routes::Route;
use crate::status::{self, Doing};

#[derive(Properties, PartialEq)]
pub struct Props {
    pub id: String,
}

#[function_component(Thread)]
pub fn thread(props: &Props) -> Html {
    let id = props.id.clone();
    let live = {
        let (id, ours) = (id.clone(), id.clone());
        use_live(
            id.clone(),
            move |change: &Change| matches!(change, Change::Thread { thread, .. } if *thread == ours),
            move || {
                let id = id.clone();
                async move { call(&ThreadGet { thread: id }).await }
            },
        )
    };
    let sending = use_state(|| false);
    let send_error = use_state(|| None::<ApiError>);

    // Whatever was unread in it, you have now seen: once per new answer.
    let unread = live.value.as_ref().is_some_and(|t| t.unread);
    {
        let id = id.clone();
        use_effect_with((id, unread), move |(id, unread)| {
            if *unread {
                let id = id.clone();
                spawn_local(async move {
                    let _ = call(&ThreadSeen { thread: id }).await;
                });
            }
        });
    }

    let on_send = {
        let (id, refresh) = (id.clone(), live.refresh.clone());
        let (sending, send_error) = (sending.clone(), send_error.clone());
        Callback::from(move |body: String| {
            let say = ThreadSay {
                thread: id.clone(),
                body,
                ..Default::default()
            };
            let (sending, send_error, refresh) =
                (sending.clone(), send_error.clone(), refresh.clone());
            sending.set(true);
            spawn_local(async move {
                match call(&say).await {
                    Ok(_) => send_error.set(None),
                    Err(e) => send_error.set(Some(e)),
                }
                sending.set(false);
                refresh.emit(());
            });
        })
    };

    let Some(thread) = live.value.as_ref() else {
        return state_line(&live.error, false);
    };
    let thread: &ThreadInfo = thread;
    // The worker isn't read here: on it and read are told apart on the
    // worker's page.
    let doing = Doing::of(thread, None);
    let closed = matches!(thread.state, ThreadState::Resolved | ThreadState::Ignored);
    html! {
        <section class="conversation">
            <nav class="crumbs small">
                <Link<Route> to={Route::Workers}>{ "Workers" }</Link<Route>>
                <span class="muted">{ format!(" / {} / ", thread.repo) }</span>
                <Link<Route> to={Route::Worker { repo: thread.repo.clone(), branch: thread.branch.clone() }} classes="mono">
                    { &thread.branch }
                </Link<Route>>
            </nav>
            <h1 class="conversation__title">
                <span class="mono">{ status::title(thread) }</span>
                <span class={classes!("chip", doing.tone())}>{ doing.as_str() }</span>
            </h1>
            { state_line(&live.error, true) }
            if let Some(commit) = &thread.addressed_by {
                <p class="small muted">{ "Done in " }<span class="mono">{ &commit[..commit.len().min(9)] }</span></p>
            }
            if let Some(quote) = &thread.quote {
                <figure class="quote">
                    <pre><code>{ quote }</code></pre>
                </figure>
            }
            <div class="messages">
                { for thread.messages.iter().map(|message| html! { <Message message={message.clone()} /> }) }
            </div>
            if let Some(error) = &*send_error {
                <p class="notice notice--bad">{ error.to_string() }</p>
            }
            <Composer
                placeholder={ if closed { "Reply to reopen it" } else { "Reply" } }
                action={ if closed { "Reopen" } else { "Send" } }
                busy={*sending}
                {on_send}
            />
        </section>
    }
}
