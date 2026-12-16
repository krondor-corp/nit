//! `GET /events` — the daemon's stream of changes, as Server-Sent Events
//! (`nit_api::events`).
//!
//! A route, not a procedure: it answers nothing, it says when to ask.
//! Each listener is sent `lagged` first, so it reads everything (what
//! changed while it was not listening), and again whenever it falls
//! behind. A comment is sent while nothing changes, so a listener whose
//! connection is gone is found out and let go.

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::get;
use axum::Router;
use futures_util::stream::{self, Stream};

use nit_api::events::Change;

use crate::state::AppState;

/// How long the stream may be quiet before a comment is sent.
const QUIET: Duration = Duration::from_secs(15);

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(events))
}

async fn events(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let listener = state.db.changes().listen();
    let changes = stream::unfold((listener, true), |(mut listener, first)| async move {
        let change = match first {
            true => Change::Lagged {},
            false => listener.next().await?,
        };
        Some((Ok(event(&change)), (listener, false)))
    });
    Sse::new(changes).keep_alive(KeepAlive::new().interval(QUIET))
}

fn event(change: &Change) -> Event {
    let (name, data) = change.to_sse();
    Event::default().event(name).data(data)
}
