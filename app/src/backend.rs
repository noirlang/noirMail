//! The bridge to the mail engine (`noirmail-core`). The backend `Session` is not
//! `Send`, so it lives on its own thread inside the backend's tokio runtime,
//! exactly as the NSH app's native module ran it. The UI sends JSON-RPC
//! frames over a channel and awaits a oneshot reply; tokio's channels are
//! executor-agnostic, so GPUI's foreground executor can await them.

use std::sync::atomic::{AtomicU64, Ordering};

use futures::{StreamExt, stream::FuturesUnordered};
use gpui_kit::{App, Global};
use noirmail_core::backend::Session;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};

enum Job {
    Request(Vec<u8>, oneshot::Sender<Option<Value>>),
    Shutdown(oneshot::Sender<()>),
}

#[derive(Clone)]
pub struct Backend {
    jobs: mpsc::UnboundedSender<Job>,
}

impl Global for Backend {}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct BackendError(pub String);

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BackendError {}

impl Backend {
    /// Starts the backend thread. Events (mail watches, outbox changes) are
    /// forwarded to `events`.
    pub fn start() -> anyhow::Result<(Self, mpsc::UnboundedReceiver<Value>)> {
        let runtime = noirmail_core::backend::runtime()?;
        let (jobs, mut queue) = mpsc::unbounded_channel::<Job>();
        let (notify, events) = mpsc::unbounded_channel::<Value>();
        std::thread::Builder::new()
            .name("noirmail-backend".into())
            .spawn(move || {
                let local = tokio::task::LocalSet::new();
                runtime.block_on(local.run_until(async move {
                    let session = Session::default();
                    let session = &session;
                    let mut stream = session.subscribe();
                    let mut streaming = true;
                    let mut inflight = FuturesUnordered::new();
                    let mut stop: Option<oneshot::Sender<()>> = None;
                    loop {
                        tokio::select! {
                            job = queue.recv(), if stop.is_none() => match job {
                                Some(Job::Request(frame, reply)) => inflight.push(async move {
                                    let _ = reply.send(session.request(&frame).await);
                                }),
                                Some(Job::Shutdown(reply)) => stop = Some(reply),
                                None => break,
                            },
                            Some(()) = inflight.next(), if !inflight.is_empty() => {}
                            event = stream.recv(), if streaming => match event {
                                Some(event) => { let _ = notify.send(event); }
                                None => streaming = false,
                            },
                            else => {}
                        }
                        if stop.is_some() && inflight.is_empty() {
                            break;
                        }
                    }
                    let _ = session.shutdown().await;
                    if let Some(reply) = stop {
                        let _ = reply.send(());
                    }
                }));
            })?;
        Ok((Self { jobs }, events))
    }

    pub fn global(cx: &App) -> Self {
        cx.global::<Backend>().clone()
    }

    /// Sends one JSON-RPC request and returns its `result`, or the error's
    /// static name.
    pub fn request(
        &self,
        method: &str,
        params: Value,
    ) -> impl std::future::Future<Output = Result<Value, BackendError>> + 'static + use<> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let frame = serde_json::to_vec(&json!({
            "jsonrpc": "2.0", "id": format!("noir-{id}"), "method": method, "params": params,
        }));
        let jobs = self.jobs.clone();
        async move {
            let frame = frame.map_err(|e| BackendError(e.to_string()))?;
            let (reply, answer) = oneshot::channel();
            jobs.send(Job::Request(frame, reply))
                .map_err(|_| BackendError("backend_unavailable".into()))?;
            match answer.await {
                Ok(Some(mut reply)) => {
                    if let Some(error) = reply.get("error") {
                        let message = error["message"].as_str().unwrap_or("backend_error");
                        return Err(BackendError(message.to_owned()));
                    }
                    Ok(reply["result"].take())
                }
                Ok(None) => Ok(Value::Null),
                Err(_) => Err(BackendError("backend_unavailable".into())),
            }
        }
    }

    /// Asks the backend to drain and stop; waits at most for its reply.
    pub fn shutdown(&self) -> impl std::future::Future<Output = ()> + 'static + use<> {
        let (reply, answer) = oneshot::channel();
        let sent = self.jobs.send(Job::Shutdown(reply)).is_ok();
        async move {
            if sent {
                let _ = answer.await;
            }
        }
    }
}
