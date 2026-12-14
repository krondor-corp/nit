//! [`listen`] — the daemon's stream of changes (`GET /events`), one
//! `EventSource` for the whole app, shared by every page listening.
//!
//! Same origin, so the relay's cookie goes with it. The browser connects
//! again by itself when the stream drops; the daemon's first event on a
//! connection is `lagged`, so every page reads again then. One the relay
//! refused (its token gone) is not retried by the browser: it is opened
//! again when a page next asks whether it is [`up`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use nit_api::events::{Change, PATH};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{EventSource, MessageEvent};

type Hear = Rc<dyn Fn(&Change)>;

/// The stream, while it is open, and who listens to it.
#[derive(Default)]
struct Stream {
    source: Option<Source>,
    listeners: Rc<RefCell<BTreeMap<u64, Hear>>>,
    next: u64,
}

/// An open `EventSource` and the closures it calls, kept as long as it.
struct Source {
    events: EventSource,
    open: Rc<Cell<bool>>,
    _handlers: Vec<Closure<dyn FnMut(MessageEvent)>>,
}

thread_local! {
    static STREAM: RefCell<Stream> = RefCell::default();
}

/// Listening: dropped, it no longer hears.
pub struct Listening(u64);

impl Drop for Listening {
    fn drop(&mut self) {
        STREAM.with(|stream| {
            stream.borrow().listeners.borrow_mut().remove(&self.0);
        });
    }
}

/// Hear every change the daemon says, until what this gives is dropped.
pub fn listen(hear: impl Fn(&Change) + 'static) -> Listening {
    STREAM.with(|stream| {
        let mut stream = stream.borrow_mut();
        let id = stream.next;
        stream.next += 1;
        stream.listeners.borrow_mut().insert(id, Rc::new(hear));
        if stream.source.is_none() {
            stream.source = open(stream.listeners.clone());
        }
        Listening(id)
    })
}

/// Whether changes are heard now. One the browser gave up on is opened
/// again.
pub fn up() -> bool {
    STREAM.with(|stream| {
        let mut stream = stream.borrow_mut();
        let closed = stream
            .source
            .as_ref()
            .is_none_or(|source| source.events.ready_state() == EventSource::CLOSED);
        if closed {
            if let Some(source) = stream.source.take() {
                source.events.close();
            }
            stream.source = open(stream.listeners.clone());
        }
        stream
            .source
            .as_ref()
            .is_some_and(|source| source.open.get())
    })
}

fn open(listeners: Rc<RefCell<BTreeMap<u64, Hear>>>) -> Option<Source> {
    let events = EventSource::new(PATH).ok()?;
    let open = Rc::new(Cell::new(false));
    let mut handlers = Vec::new();
    for name in Change::NAMES {
        let (listeners, open) = (listeners.clone(), open.clone());
        let handler = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            open.set(true);
            let data = event.data().as_string().unwrap_or_default();
            let Some(change) = Change::from_sse(&event.type_(), &data) else {
                return;
            };
            // Taken out first: a listener may stop listening as it hears.
            let hearing: Vec<Hear> = listeners.borrow().values().cloned().collect();
            for hear in hearing {
                hear(&change);
            }
        });
        events
            .add_event_listener_with_callback(name, handler.as_ref().unchecked_ref())
            .ok()?;
        handlers.push(handler);
    }
    let down = open.clone();
    let error = Closure::<dyn FnMut(MessageEvent)>::new(move |_| down.set(false));
    events.set_onerror(Some(error.as_ref().unchecked_ref()));
    handlers.push(error);
    Some(Source {
        events,
        open,
        _handlers: handlers,
    })
}
