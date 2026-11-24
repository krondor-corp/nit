//! Minimal runtime for long-running services with graceful shutdown.
//!
//! * [`Service`] — anything that runs over shared state until told to stop.
//! * [`ShutdownHandle`] — listens for SIGINT/SIGTERM, tells every service,
//!   and waits for them to finish.
//!
//! `main` builds the state, spawns each service with a clone of the
//! shutdown receiver, and waits on the handle. Each service owns its own
//! wind-down: it selects on `shutdown_rx.changed()`.

use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::task::Poll;
use std::time::Duration;

use tokio::signal::unix::{signal, SignalKind};
use tokio::sync::{watch, Notify};
use tokio::task::JoinHandle;

/// How long services get to finish after a signal before the process exits
/// anyway.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(30);

/// A long-running service over shared state. Implement [`run`](Service::run);
/// [`spawn`](Service::spawn) comes for free.
#[async_trait::async_trait]
pub trait Service: Send + 'static {
    /// The shared state this service runs over.
    type State: Clone + Send + Sync + 'static;

    /// What the handle calls this service in its logs.
    const NAME: &'static str;

    /// Run until `shutdown_rx` fires or the service is done.
    async fn run(state: Self::State, shutdown_rx: watch::Receiver<()>);

    fn spawn(
        state: Self::State,
        shutdown_rx: watch::Receiver<()>,
    ) -> (&'static str, JoinHandle<()>) {
        (Self::NAME, tokio::spawn(Self::run(state, shutdown_rx)))
    }
}

/// Broadcasts shutdown to every service on SIGINT or SIGTERM and waits for
/// them.
pub struct ShutdownHandle {
    tx: watch::Sender<()>,
    handles: Vec<(&'static str, JoinHandle<()>)>,
}

impl ShutdownHandle {
    /// The handle, and the receiver to clone into each service.
    pub fn new() -> (Self, watch::Receiver<()>) {
        let (tx, rx) = watch::channel(());
        (
            Self {
                tx,
                handles: Vec::new(),
            },
            rx,
        )
    }

    pub fn push(&mut self, service: (&'static str, JoinHandle<()>)) {
        self.handles.push(service);
    }

    /// Block until a signal arrives, `stop` is notified, or a service ends
    /// on its own; then give the rest [`SHUTDOWN_TIMEOUT`] to finish.
    pub async fn wait(mut self, stop: &Notify) {
        let mut sigint = signal(SignalKind::interrupt()).expect("SIGINT handler");
        let mut sigterm = signal(SignalKind::terminate()).expect("SIGTERM handler");
        let mut ended = None;
        {
            let any_ended = futures_any(&mut self.handles);
            tokio::select! {
                _ = sigint.recv() => tracing::info!("SIGINT: shutting down"),
                _ = sigterm.recv() => tracing::info!("SIGTERM: shutting down"),
                _ = stop.notified() => tracing::info!("asked to stop: shutting down"),
                index = any_ended => ended = Some(index),
            }
        }
        if let Some(index) = ended {
            let (name, _) = self.handles.remove(index);
            tracing::error!("{name} stopped on its own: shutting down");
        }
        let _ = self.tx.send(());
        let drain = async {
            for (name, handle) in self.handles {
                if let Err(e) = handle.await {
                    tracing::error!("{name} did not stop cleanly: {e}");
                }
            }
        };
        if tokio::time::timeout(SHUTDOWN_TIMEOUT, drain).await.is_err() {
            tracing::error!("services still running after {SHUTDOWN_TIMEOUT:?}: exiting anyway");
        }
    }
}

/// The index of the first service whose task finishes.
async fn futures_any(handles: &mut [(&'static str, JoinHandle<()>)]) -> usize {
    poll_fn(|cx| {
        for (i, (_, handle)) in handles.iter_mut().enumerate() {
            if Pin::new(handle).poll(cx).is_ready() {
                return Poll::Ready(i);
            }
        }
        Poll::Pending
    })
    .await
}
