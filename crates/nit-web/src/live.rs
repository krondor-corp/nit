//! [`use_live`] — what a page shows from the daemon, read again every few
//! seconds and at once after you change something.
//!
//! The daemon has no stream of changes yet, so the app asks, as the TUI
//! does (every second there; less often here, a page being read rather
//! than watched). An answer to an older question than the last one asked
//! is dropped, so a slow one never overwrites a newer.

use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use gloo_timers::callback::Interval;
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;

use crate::api::ApiError;

/// How often a page reads again.
const EVERY: Duration = Duration::from_secs(3);

/// What a page has read: nothing yet, the last answer, or why it failed
/// (with the last answer, if there was one, still shown).
#[derive(Debug, Clone, PartialEq)]
pub struct Live<T> {
    pub value: Option<Rc<T>>,
    pub error: Option<ApiError>,
    /// Read again now: after you change something.
    pub refresh: Callback<()>,
}

/// Read with `fetch` now, every [`EVERY`], and on `refresh`; afresh
/// when `key` changes (another worker, another thread).
#[hook]
pub fn use_live<T, F, Fut>(key: String, fetch: F) -> Live<T>
where
    T: 'static,
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = Result<T, ApiError>> + 'static,
{
    let value = use_state(|| None::<Rc<T>>);
    let error = use_state(|| None::<ApiError>);
    // How many reads were asked for: only the last one's answer is kept.
    let asked = use_mut_ref(|| 0u64);
    // This render's `fetch`, which reads asked for later use.
    let latest = use_mut_ref(|| None::<Rc<F>>);
    *latest.borrow_mut() = Some(Rc::new(fetch));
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
            let again = read.clone();
            let interval = Interval::new(EVERY.as_millis() as u32, move || again.emit(()));
            move || drop(interval)
        });
    }
    Live {
        value: (*value).clone(),
        error: (*error).clone(),
        refresh: read,
    }
}
