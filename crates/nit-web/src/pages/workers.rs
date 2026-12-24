//! Every worker, by repo: what each is doing, its PR, its last commit,
//! and how many of its threads are back with you.

use nit_api::threads::{Inbox, InboxOutput};
use nit_api::worktrees::{WorktreeInfo, WorktreeLs, WorktreeLsOutput};
use yew::prelude::*;
use yew_router::prelude::*;

use super::state_line;
use crate::api::{call, ApiError};
use crate::live::use_live;
use crate::routes::Route;
use crate::status;
use crate::time;

struct Seen {
    workers: WorktreeLsOutput,
    inbox: InboxOutput,
}

async fn read() -> Result<Seen, ApiError> {
    let workers = call(&WorktreeLs {
        agents: true,
        ..Default::default()
    })
    .await?;
    let inbox = call(&Inbox {}).await?;
    Ok(Seen { workers, inbox })
}

#[function_component(Workers)]
pub fn workers() -> Html {
    // Every change is about one of them.
    let live = use_live("workers".into(), |_| true, read);
    let Some(seen) = live.value.as_ref() else {
        return state_line(&live.error, false);
    };
    let mut repos: Vec<&str> = seen
        .workers
        .worktrees
        .iter()
        .map(|w| w.repo.as_str())
        .collect();
    repos.dedup();
    html! {
        <section>
            <h1>{ "Workers" }</h1>
            { state_line(&live.error, true) }
            if repos.is_empty() {
                <p class="muted">{ "No workers yet: start one with `nit spawn`, or from the TUI." }</p>
            }
            { for repos.into_iter().map(|repo| {
                let workers = seen.workers.worktrees.iter().filter(|w| w.repo == repo);
                html! {
                    <section class="repo">
                        <h2 class="repo__name mono">{ repo }</h2>
                        <ul class="cards">
                            { for workers.map(|worker| card(worker, &seen.inbox)) }
                        </ul>
                    </section>
                }
            }) }
        </section>
    }
}

fn card(worker: &WorktreeInfo, inbox: &InboxOutput) -> Html {
    let (state, tone) = status::worker(worker);
    let ready = inbox
        .threads
        .iter()
        .filter(|t| t.repo == worker.repo && t.branch == worker.branch)
        .count();
    let route = Route::Worker {
        repo: worker.repo.clone(),
        branch: worker.branch.clone(),
    };
    html! {
        <li class="card">
            <div class="card__top">
                <Link<Route> to={route} classes="card__title mono">{ &worker.branch }</Link<Route>>
                <span class={classes!("chip", tone)}>{ state }</span>
            </div>
            <div class="card__meta small muted">
                if let Some(issue) = &worker.issue { <span class="mono">{ issue }</span> }
                if let Some(agent) = &worker.agent { <span>{ agent }</span> }
                if let Some(pr) = &worker.pr {
                    <a href={pr.url.clone()} target="_blank" rel="noopener noreferrer">
                        { format!("PR #{}{}", pr.number, if pr.state == "open" { String::new() } else { format!(" ({})", pr.state) }) }
                    </a>
                }
                if ready > 0 {
                    <span class="chip tone-you">{ format!("{ready} for you") }</span>
                }
            </div>
            <div class="card__commit small">
                { match &worker.last_commit {
                    Some(commit) => html! {
                        <>
                            <span class="mono muted">{ &commit.id[..commit.id.len().min(7)] }</span>
                            { " " }{ &commit.subject }
                            <span class="muted">{ format!(" · {}", time::ago(&commit.at)) }</span>
                        </>
                    },
                    None if worker.home_of.is_some() => html! {
                        <span class="muted">{ "in its profile's home" }</span>
                    },
                    None => html! { <span class="muted">{ "no commits yet" }</span> },
                } }
            </div>
            if let Some(error) = &worker.error {
                <pre class="card__error small">{ error }</pre>
            }
        </li>
    }
}
