//! The window's side of MCP: the HTTP server on a thread of its own, started and stopped at will.

use super::{CALL_TIMEOUT, Call, Output, handle_text};
use eframe::egui;
use serde_json::Value;
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The server's side in the window: calls to run, and how the server started.
#[derive(Debug)]
pub(crate) struct Server {
    pub(crate) calls: mpsc::Receiver<Call>,
    /// The address served, or why there is none.
    pub(crate) state: Result<String, String>,
    listener: Option<Listener>,
}

/// The thread that answers, and what it listens with.
struct Listener {
    http: Arc<tiny_http::Server>,
    thread: JoinHandle<()>,
}

impl std::fmt::Debug for Listener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Listener({:?})", self.http.server_addr())
    }
}

/// How long to wait for a port that has just been given up.
pub(crate) const RELEASE: Duration = Duration::from_millis(500);

impl Server {
    /// Starts listening on localhost at `port`; calls wake `ctx`.
    ///
    /// A port still taken is tried again for up to `wait`: one just given up is free only a
    /// moment later.
    pub(crate) fn start(ctx: &egui::Context, port: u16, wait: Duration) -> Self {
        let (sender, calls) = mpsc::channel();
        let started = listen(port, wait)
            .map_err(|e| {
                format!(
                    "port {port} is taken ({e}); another Petri Illustrator window may be serving"
                )
            })
            .and_then(|http| {
                let http = Arc::new(http);
                let (served, ctx) = (Arc::clone(&http), ctx.clone());
                std::thread::Builder::new()
                    .name("mcp".into())
                    .spawn(move || serve(&served, &sender, &ctx))
                    .map(|thread| Listener { http, thread })
                    .map_err(|e| e.to_string())
            });
        let (listener, state) = match started {
            Ok(listener) => (Some(listener), Ok(format!("http://127.0.0.1:{port}/mcp"))),
            Err(e) => (None, Err(e)),
        };
        Self {
            calls,
            state,
            listener,
        }
    }

    /// Stops listening and gives the port up. Calls not yet run are answered that MCP is off.
    pub(crate) fn stop(self) {
        let Self {
            calls, listener, ..
        } = self;
        for call in calls.try_iter() {
            let _ = call.reply.send(Err(super::OFF.to_owned()));
        }
        // From here on a call fails at once instead of waiting for the window.
        drop(calls);
        let Some(Listener { http, thread }) = listener else {
            return;
        };
        http.unblock();
        // The port is free when the thread, too, has let go of the server; not to hold the
        // window up if a client is slow to take its answer.
        let until = Instant::now() + RELEASE;
        while !thread.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn listen(
    port: u16,
    wait: Duration,
) -> Result<tiny_http::Server, Box<dyn std::error::Error + Send + Sync>> {
    let until = Instant::now() + wait;
    loop {
        match tiny_http::Server::http(("127.0.0.1", port)) {
            Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            result => return result,
        }
    }
}

fn serve(server: &tiny_http::Server, calls: &mpsc::Sender<Call>, ctx: &egui::Context) {
    for mut request in server.incoming_requests() {
        // Only local programs, not web pages a browser was sent to (DNS rebinding).
        let foreign_origin = request.headers().iter().any(|h| {
            h.field.equiv("Origin") && {
                let origin = h.value.as_str();
                !(origin == "null"
                    || origin.starts_with("http://127.0.0.1")
                    || origin.starts_with("http://localhost"))
            }
        });
        let response = if foreign_origin {
            status(403).boxed()
        } else if request.url() != "/mcp" && request.url() != "/" {
            status(404).boxed()
        } else if *request.method() != tiny_http::Method::Post {
            status(405).boxed()
        } else {
            let mut body = String::new();
            match request.as_reader().read_to_string(&mut body) {
                Ok(_) => match handle_text(&body, &|tool, arguments| {
                    call_window(calls, ctx, tool, arguments)
                }) {
                    Some(text) => tiny_http::Response::from_string(text)
                        .with_header(json_header())
                        .boxed(),
                    None => status(202).boxed(),
                },
                Err(_) => status(400).boxed(),
            }
        };
        let _ = request.respond(response);
    }
}

fn json_header() -> tiny_http::Header {
    tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
        .unwrap_or_else(|()| unreachable!("a valid header"))
}

pub(super) fn status(code: u16) -> tiny_http::Response<std::io::Empty> {
    tiny_http::Response::empty(code)
}

/// Hands a tool call to the window and waits for its result.
fn call_window(
    calls: &mpsc::Sender<Call>,
    ctx: &egui::Context,
    tool: &str,
    arguments: Value,
) -> Result<Output, String> {
    let (reply, result) = mpsc::channel();
    calls
        .send(Call {
            tool: tool.to_owned(),
            arguments,
            reply,
        })
        .map_err(|_| super::OFF.to_owned())?;
    ctx.request_repaint();
    result.recv_timeout(CALL_TIMEOUT).map_err(|e| match e {
        mpsc::RecvTimeoutError::Timeout => "the window did not answer in time".to_owned(),
        mpsc::RecvTimeoutError::Disconnected => super::OFF.to_owned(),
    })?
}
