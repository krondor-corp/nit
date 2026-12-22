//! A worker: what it is doing, its threads by whose move it is, and
//! beside them its timeline. A new thread on the worker as a whole is
//! written here.

use nit_api::events::Change;
use nit_api::threads::{ThreadComment, ThreadInfo, ThreadLs, ThreadLsOutput};
use nit_api::worktrees::{WorktreeInfo, WorktreeLs, WorktreeLsOutput};
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;
use yew_router::prelude::*;

use super::state_line;
use super::timeline::Timeline;
use crate::api::{call, ApiError};
use crate::components::composer::Composer;
use crate::live::use_live;
use crate::routes::Route;
use crate::status::{self, Doing, Group};
use crate::time;

#[derive(Properties, PartialEq)]
pub struct Props {
    pub repo: String,
    pub branch: String,
}

/// What the page reads of it.
#[derive(PartialEq)]
pub struct Seen {
    /// None once its worktree is gone.
    pub worker: Option<WorktreeInfo>,
    pub threads: ThreadLsOutput,
}

async fn read(repo: String, branch: String) -> Result<Seen, ApiError> {
    let WorktreeLsOutput { worktrees } = call(&WorktreeLs {
        repo: Some(repo.clone()),
        agents: true,
        ..Default::default()
    })
    .await?;
    let worker = worktrees.into_iter().find(|w| w.branch == branch);
    let threads = call(&ThreadLs {
        repo: Some(repo),
        branch: Some(branch),
    })
    .await?;
    Ok(Seen { worker, threads })
}

#[function_component(Worker)]
pub fn worker(props: &Props) -> Html {
    let (repo, branch) = (props.repo.clone(), props.branch.clone());
    let live = {
        let (repo, branch) = (repo.clone(), branch.clone());
        let ours = (repo.clone(), branch.clone());
        use_live(
            format!("{repo}/{branch}"),
            move |change: &Change| change.worker() == Some((&ours.0, &ours.1)),
            move || read(repo.clone(), branch.clone()),
        )
    };
    let show_resolved = use_state(|| false);
    let sending = use_state(|| false);
    let send_error = use_state(|| None::<ApiError>);
    let navigator = use_navigator();

    let on_send = {
        let (repo, branch) = (repo.clone(), branch.clone());
        let (sending, send_error) = (sending.clone(), send_error.clone());
        Callback::from(move |body: String| {
            let comment = ThreadComment {
                repo: repo.clone(),
                branch: branch.clone(),
                body,
                path: None,
                lines: None,
                snapshot: None,
            };
            let (sending, send_error, navigator) =
                (sending.clone(), send_error.clone(), navigator.clone());
            sending.set(true);
            spawn_local(async move {
                match call(&comment).await {
                    Ok(thread) => {
                        send_error.set(None);
                        if let Some(navigator) = navigator {
                            navigator.push(&Route::Thread { id: thread.id });
                        }
                    }
                    Err(e) => send_error.set(Some(e)),
                }
                sending.set(false);
            });
        })
    };

    let Some(seen) = live.value.as_ref() else {
        return state_line(&live.error, false);
    };
    let worker = seen.worker.as_ref();
    let threads: Vec<&ThreadInfo> = seen.threads.threads.iter().collect();
    html! {
        <section class="worker">
            <nav class="crumbs small">
                <Link<Route> to={Route::Workers}>{ "Workers" }</Link<Route>>
                <span class="muted">{ format!(" / {repo} /") }</span>
            </nav>
            <h1 class="mono">{ &branch }</h1>
            { state_line(&live.error, true) }
            { match worker {
                Some(worker) => summary(worker),
                None => html! { <p class="muted">{ "Its worktree is gone; its threads stay." }</p> },
            } }
            <div class="worker__columns">
            <div>
            { for Group::ALL.into_iter().map(|group| {
                let mut in_it: Vec<&ThreadInfo> = threads
                    .iter()
                    .copied()
                    .filter(|t| Group::of(Doing::of(t, worker)) == group)
                    .collect();
                in_it.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                if in_it.is_empty() {
                    return html! {};
                }
                let folded = group == Group::Resolved && !*show_resolved;
                let toggle = {
                    let show_resolved = show_resolved.clone();
                    Callback::from(move |_: MouseEvent| show_resolved.set(!*show_resolved))
                };
                html! {
                    <section class="group">
                        <h2 class="group__head">
                            { group.as_str() }<span class="muted">{ format!(" · {}", in_it.len()) }</span>
                            if group == Group::Resolved {
                                <button class="link small" onclick={toggle}>
                                    { if folded { "show" } else { "hide" } }
                                </button>
                            }
                        </h2>
                        if !folded {
                            <ul class="threads">
                                { for in_it.into_iter().map(|thread| row(thread, worker)) }
                            </ul>
                        }
                    </section>
                }
            }) }
            <section class="group">
                <h2 class="group__head">{ "A new thread on the worker" }</h2>
                if let Some(error) = &*send_error {
                    <p class="notice notice--bad">{ error.to_string() }</p>
                }
                <Composer
                    placeholder="Tell the agent something about the work as a whole"
                    action="Start thread"
                    busy={*sending}
                    {on_send}
                />
            </section>
            </div>
            <Timeline key={format!("{repo}/{branch}")} repo={repo.clone()} branch={branch.clone()} seen={seen.clone()} />
            </div>
        </section>
    }
}

fn summary(worker: &WorktreeInfo) -> Html {
    let (state, tone) = status::worker(worker);
    html! {
        <div class="summary small">
            <span class={classes!("chip", tone)}>{ state }</span>
            if let Some(issue) = &worker.issue { <span class="mono">{ issue }</span> }
            if let Some(agent) = &worker.agent { <span class="muted">{ agent }</span> }
            if let Some(pr) = &worker.pr {
                <a href={pr.url.clone()} target="_blank" rel="noopener noreferrer">
                    { format!("PR #{} ({})", pr.number, pr.state) }
                </a>
            }
            if let Some(session) = &worker.session {
                <span class="muted mono" title="Attach with `o` in the TUI">
                    { format!("{} · {session}", worker.mux.as_deref().unwrap_or("session")) }
                </span>
            }
            if let Some(error) = &worker.error { <pre class="card__error">{ error }</pre> }
        </div>
    }
}

fn row(thread: &ThreadInfo, worker: Option<&WorktreeInfo>) -> Html {
    let doing = Doing::of(thread, worker);
    html! {
        <li class={classes!("thread-row", thread.unread.then_some("unread"))}>
            <Link<Route> to={Route::Thread { id: thread.id.clone() }} classes="thread-row__link">
                <span class="thread-row__title mono">{ status::title(thread) }</span>
                <span class={classes!("chip", doing.tone())}>{ doing.as_str() }</span>
                <span class="thread-row__gist">{ status::gist(thread) }</span>
                <span class="thread-row__when small muted">{ time::ago(&thread.updated_at) }</span>
            </Link<Route>>
        </li>
    }
}
