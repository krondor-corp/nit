//! A worker's timeline: what its agent did and what was said, as one
//! conversation, the newest at the bottom. Its steps are read once, then
//! heard on the stream as they come; its threads are the page's.

use std::rc::Rc;

use gloo_timers::callback::Interval;
use nit_api::events::Change;
use nit_api::workers::{StepInfo, StepKind, WorkerSteps, MAX_STEPS};
use nit_view::{Entry, Item, Mark, Shown, Timeline as Steps, Turn};
use wasm_bindgen_futures::spawn_local;
use web_sys::Element;
use yew::prelude::*;
use yew_router::prelude::*;

use super::state_line;
use super::worker::Seen;
use crate::api::{call, ApiError};
use crate::changes;
use crate::components::message::Message;
use crate::live::use_live;
use crate::markdown;
use crate::routes::Route;
use crate::status;
use crate::time;

/// How near the bottom still counts as at it, in pixels.
const NEAR: i32 = 40;

#[derive(Properties, PartialEq)]
pub struct Props {
    pub repo: String,
    pub branch: String,
    /// The worker and its threads, as the page last read them.
    pub seen: Rc<Seen>,
}

/// The steps, from every read and everything heard, in whichever order.
#[derive(Default, PartialEq)]
struct Kept(Steps);

enum Learnt {
    Heard(StepInfo),
    Newest(Vec<StepInfo>),
    Before(Vec<StepInfo>),
}

impl Reducible for Kept {
    type Action = Learnt;

    fn reduce(self: Rc<Self>, learnt: Learnt) -> Rc<Self> {
        let mut steps = self.0.clone();
        match learnt {
            Learnt::Heard(step) => steps.hear(step),
            Learnt::Newest(read) => steps.newest(read, MAX_STEPS),
            Learnt::Before(read) => steps.before(read, MAX_STEPS),
        }
        Rc::new(Self(steps))
    }
}

/// Where the reader is in what scrolls.
#[derive(Clone, Copy)]
enum Place {
    /// At the bottom: what comes next is followed.
    Bottom,
    /// Reading further up: left alone.
    Up,
    /// Earlier steps are coming in above: this far from the bottom.
    Above(i32),
}

async fn read(
    repo: String,
    branch: String,
    before: Option<i64>,
) -> Result<Vec<StepInfo>, ApiError> {
    let asked = WorkerSteps {
        repo,
        branch,
        before,
        brief: true,
        limit: Some(MAX_STEPS),
        ..Default::default()
    };
    Ok(call(&asked).await?.steps)
}

/// Keyed by its worker where it is used: another's starts afresh.
#[function_component(Timeline)]
pub fn timeline(props: &Props) -> Html {
    let kept = use_reducer(Kept::default);
    let live = {
        let (repo, branch) = (props.repo.clone(), props.branch.clone());
        // Steps are heard whole: only what was missed is read again.
        use_live(
            format!("{repo}/{branch}"),
            |_: &Change| false,
            move || read(repo.clone(), branch.clone(), None),
        )
    };
    {
        let kept = kept.dispatcher();
        use_effect_with(live.value.clone(), move |newest| {
            if let Some(newest) = newest {
                kept.dispatch(Learnt::Newest(newest.to_vec()));
            }
        });
    }
    {
        let kept = kept.dispatcher();
        let ours = (props.repo.clone(), props.branch.clone());
        use_effect_with(ours, move |ours| {
            let ours = ours.clone();
            let listening = changes::listen(move |change| match change {
                Change::Step { step, .. } if change.worker() == Some((&ours.0, &ours.1)) => {
                    kept.dispatch(Learnt::Heard((**step).clone()));
                }
                _ => {}
            });
            move || drop(listening)
        });
    }

    let entries = kept
        .0
        .entries(&props.seen.threads.threads, props.seen.worker.as_ref());
    // How long a call has run is said by the second.
    let running = entries.iter().any(|entry| match entry {
        Entry::Turn(turn) => turn
            .items
            .iter()
            .any(|item| matches!(item, Item::Step(step) if step.mark(turn.live) == Mark::Running)),
        Entry::Between(_) => false,
    });
    let tick = use_force_update();
    use_effect_with(running, move |running| {
        let ticking = running.then(|| Interval::new(1_000, move || tick.force_update()));
        move || drop(ticking)
    });

    let scrolled = use_node_ref();
    let place = use_mut_ref(|| Place::Bottom);
    {
        let (scrolled, place) = (scrolled.clone(), place.clone());
        // When there is more to show, and not at every tick.
        use_effect_with((kept.clone(), props.seen.clone()), move |_| {
            let Some(element) = scrolled.cast::<Element>() else {
                return;
            };
            let at = *place.borrow();
            match at {
                Place::Bottom => element.set_scroll_top(element.scroll_height()),
                Place::Above(below) => element.set_scroll_top(element.scroll_height() - below),
                Place::Up => {}
            }
        });
    }
    let onscroll = {
        let (scrolled, place) = (scrolled.clone(), place.clone());
        Callback::from(move |_: Event| {
            if let Some(element) = scrolled.cast::<Element>() {
                let below =
                    element.scroll_height() - element.scroll_top() - element.client_height();
                *place.borrow_mut() = match below <= NEAR {
                    true => Place::Bottom,
                    false => Place::Up,
                };
            }
        })
    };

    // One who opens a prompt is reading it.
    let onopen = {
        let place = place.clone();
        Callback::from(move |_: MouseEvent| *place.borrow_mut() = Place::Up)
    };

    let reading = use_state(|| false);
    let failed = use_state(|| None::<ApiError>);
    let earlier = {
        let (repo, branch, first) = (props.repo.clone(), props.branch.clone(), kept.0.first());
        let (kept, reading, failed) = (kept.dispatcher(), reading.clone(), failed.clone());
        let (scrolled, place) = (scrolled.clone(), place.clone());
        Callback::from(move |_: MouseEvent| {
            let asked = read(repo.clone(), branch.clone(), first);
            let (kept, reading, failed) = (kept.clone(), reading.clone(), failed.clone());
            let (scrolled, place) = (scrolled.clone(), place.clone());
            reading.set(true);
            spawn_local(async move {
                match asked.await {
                    Ok(steps) => {
                        if let Some(element) = scrolled.cast::<Element>() {
                            *place.borrow_mut() =
                                Place::Above(element.scroll_height() - element.scroll_top());
                        }
                        failed.set(None);
                        kept.dispatch(Learnt::Before(steps));
                    }
                    Err(e) => failed.set(Some(e)),
                }
                reading.set(false);
            });
        })
    };

    html! {
        <section class="timeline">
            <h2 class="group__head">{ "timeline" }</h2>
            { state_line(&live.error, live.value.is_some()) }
            { state_line(&failed, true) }
            if live.value.is_some() && entries.is_empty() {
                <p class="muted">{ "Nothing yet: what its agent does shows here as it does it." }</p>
            }
            <div class="timeline__scroll" ref={scrolled} {onscroll}>
                if kept.0.has_earlier() {
                    <button class="link small" disabled={*reading} onclick={earlier}>
                        { if *reading { "reading…" } else { "earlier steps" } }
                    </button>
                }
                { for entries.iter().map(|entry| match entry {
                    Entry::Turn(turn) => self::turn(turn, &onopen),
                    Entry::Between(item) => self::item(item, false),
                }) }
            </div>
        </section>
    }
}

/// A turn: what began it, then what was done and said in it.
fn turn(turn: &Turn, onopen: &Callback<MouseEvent>) -> Html {
    let head = match turn.prompt {
        Some(prompt) => {
            let subject = prompt.step.subject.clone().unwrap_or_default();
            let when = html! { <span class="muted small">{ time::ago(&prompt.at) }</span> };
            match &prompt.step.text {
                // More was said than its line shows.
                Some(text) if text.trim() != subject => html! {
                    <details class="turn__prompt">
                        <summary onclick={onopen.clone()}>{ subject }{ " " }{ when }</summary>
                        <pre>{ text }</pre>
                    </details>
                },
                _ => html! { <p class="turn__prompt">{ subject }{ " " }{ when }</p> },
            }
        }
        None => html! { <p class="turn__prompt muted">{ "kept going" }</p> },
    };
    html! {
        <section class={classes!("turn", turn.live.then_some("live"))}>
            { head }
            { for turn.items.iter().map(|item| self::item(item, turn.live)) }
            { for turn.stopped.map(|stopped| step(stopped, false)) }
        </section>
    }
}

fn item(item: &Item, live: bool) -> Html {
    match item {
        Item::Step(done) => step(done, live),
        Item::Message { thread, message } => {
            let route = Route::Thread {
                id: thread.id.clone(),
            };
            html! {
                <div class="messages said">
                    <Message message={(*message).clone()}>
                        <Link<Route> to={route}>{ status::title(thread) }</Link<Route>>
                    </Message>
                </div>
            }
        }
    }
}

/// A step's line: `✓ Bash make check`; under way, with how long it has
/// run. What the agent said is given whole.
fn step(step: &StepInfo, live: bool) -> Html {
    if let (StepKind::Said, Some(text)) = (step.step.kind, &step.step.text) {
        let said = Html::from_html_unchecked(AttrValue::from(markdown::to_html(text)));
        return html! { <div class="says prose">{ said }</div> };
    }
    let mark = step.mark(live);
    let tone = match mark {
        Mark::Running => "tone-busy",
        Mark::Failed => "tone-bad",
        Mark::Ok | Mark::Unfinished | Mark::Note => "tone-wait",
    };
    let words = match (step.step.kind, &step.step.subject) {
        (StepKind::Tool, Some(subject)) => html! {
            <>
                <b>{ step.step.tool.as_deref().unwrap_or("a tool") }</b>
                { " " }<span class="mono">{ subject }</span>
            </>
        },
        _ => html! { { step.words() } },
    };
    let ran = (mark == Mark::Running)
        .then(|| time::since(&step.at))
        .flatten()
        .map(|seconds| format!(" · {}", time::for_how_long(seconds)));
    html! {
        <p class={classes!("step", (mark == Mark::Note).then_some("muted"))} title={step.words()}>
            <span class={classes!("step__mark", tone)}>{ mark.glyph() }</span>
            <span class="step__words">{ words }</span>
            <span class="tone-busy">{ ran }</span>
        </p>
    }
}
