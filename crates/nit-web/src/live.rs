//! [`use_live`] — what a page shows from the daemon, read again when the
//! daemon says it changed, and at once after you change something.
//!
//! The daemon says what changed on its stream ([`changes`](crate::changes)),
//! by id; a page says which changes are its own, and reads again with the
//! procedures it already calls. A burst of changes is one read. While the
//! stream can't be heard, a page reads every so often instead. An answer
//! to an older question than the last one asked is dropped, so a slow one
//! never overwrites a newer.

use std::cell::Cell;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use gloo_timers::callback::{Interval, Timeout};
use nit_api::events::Change;
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;

use crate::api::ApiError;
use crate::changes;

/// How often a page reads again while the stream of changes is down.
const UNHEARD: Duration = Duration::from_secs(30);

/// How long after a change a page waits for others like it, to read
/// them in one.
const SETTLE: Duration = Duration::from_millis(100);

/// What a page has read: nothing yet, the last answer, or why it failed
/// (with the last answer, if there was one, still shown).
#[derive(Debug, Clone, PartialEq)]
pub struct Live<T> {
    pub value: Option<Rc<T>>,
    pub error: Option<ApiError>,
    /// Read again now: after you change something.
    pub refresh: Callback<()>,
}

/// Read with `fetch` now, on a change it `hears` (and on `lagged`, which
/// every page hears), and on `refresh`; afresh when `key` changes
/// (another worker, another thread).
#[hook]
pub fn use_live<T, H, F, Fut>(key: String, hears: H, fetch: F) -> Live<T>
where
    T: 'static,
    H: Fn(&Change) -> bool + 'static,
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = Result<T, ApiError>> + 'static,
{
    let value = use_state(|| None::<Rc<T>>);
    let error = use_state(|| None::<ApiError>);
    // How many reads were asked for: only the last one's answer is kept.
    let asked = use_mut_ref(|| 0u64);
    // This render's `fetch` and `hears`, which what was set up earlier
    // uses.
    let latest = use_mut_ref(|| None::<Rc<F>>);
    *latest.borrow_mut() = Some(Rc::new(fetch));
    let hearing = use_mut_ref(|| None::<Rc<H>>);
    *hearing.borrow_mut() = Some(Rc::new(hears));
    let read = {
        let (value, error, asked, latest) =
            (value.clone(), error.clone(), asked.clone(), latest.clone());
        Callback::from(move |_: ()| {
            let Some(fetch) = latest.borrow().clone() else {
                return;
            };
            let this = {
                let mut asked = asked.borrow_mut();
                *asked += 1;
                *asked
            };
            let (value, error, asked) = (value.clone(), error.clone(), asked.clone());
            spawn_local(async move {
                let answer = fetch().await;
                if *asked.borrow() != this {
                    return;
                }
                match answer {
                    Ok(answer) => {
                        value.set(Some(Rc::new(answer)));
                        error.set(None);
                    }
                    Err(e) => error.set(Some(e)),
                }
            });
        })
    };
    {
        let (read, value, error) = (read.clone(), value.clone(), error.clone());
        use_effect_with(key, move |_| {
            value.set(None);
            error.set(None);
            read.emit(());
            // A change it hears is read a moment later, with any others
            // that come meanwhile.
            let settling = Rc::new(Cell::new(false));
            let soon = {
                let read = read.clone();
                move || {
                    if settling.replace(true) {
                        return;
                    }
                    let (read, settling) = (read.clone(), settling.clone());
                    Timeout::new(SETTLE.as_millis() as u32, move || {
                        settling.set(false);
                        read.emit(());
                    })
                    .forget();
                }
            };
            let listening = changes::listen(move |change| {
                let hears = hearing.borrow().clone();
                let ours =
                    matches!(change, Change::Lagged {}) || hears.is_some_and(|hears| hears(change));
                if ours {
                    soon();
                }
            });
            let again = read.clone();
            let unheard = Interval::new(UNHEARD.as_millis() as u32, move || {
                if !changes::up() {
                    again.emit(());
                }
            });
            move || {
                drop(listening);
                drop(unheard);
            }
        });
    }
    Live {
        value: (*value).clone(),
        error: (*error).clone(),
        refresh: read,
    }
}
