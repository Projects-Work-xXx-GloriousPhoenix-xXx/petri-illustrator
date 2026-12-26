//! The Model Context Protocol (MCP) server: lets an AI assistant read and edit the net open in
//! the window, run simulations, and save or export it.
//!
//! The window listens on `http://127.0.0.1:<port>/mcp` (JSON-RPC over HTTP POST). Assistants
//! that talk to a program over its standard input and output start `petri-illustrator
//! --mcp-stdio`, a bridge that passes each message on to the window, and opens the window for the
//! first tool call if it is not running.
//!
//! The protocol itself (`initialize`, `tools/list`, `ping`) is answered on the server's thread;
//! a tool call is handed to the window, which runs it in its next frame on the net it shows:
//! the user sees the change at once and can undo it.

#[cfg(test)]
mod tests;

use eframe::egui;
use serde_json::{Value, json};
use std::io::{BufRead as _, Read as _, Write as _};
use std::sync::mpsc;
use std::time::Duration;

/// The window opened by the bridge gets this flag: it starts minimized and without the focus.
pub(crate) const BACKGROUND_FLAG: &str = "--background";

/// The port when `PETRI_ILLUSTRATOR_MCP_PORT` does not set one. (PetriObjModelPaint uses 8765.)
pub(crate) const DEFAULT_PORT: u16 = 8766;

/// Newest protocol version this server knows; an older one the client asks for is accepted.
const PROTOCOL: &str = "2025-06-18";

const KNOWN_PROTOCOLS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];

/// How long a tool call may wait for the window (a long simulation, a busy dialog).
const CALL_TIMEOUT: Duration = Duration::from_secs(300);

pub(crate) fn port() -> u16 {
    std::env::var("PETRI_ILLUSTRATOR_MCP_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

/// What a tool returns: JSON for the assistant to read, or a picture with a note.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Output {
    Json(Value),
    Image { png: Vec<u8>, note: String },
}

/// A tool call waiting for the window.
#[derive(Debug)]
pub(crate) struct Call {
    pub(crate) tool: String,
    pub(crate) arguments: Value,
    pub(crate) reply: mpsc::Sender<Result<Output, String>>,
}

/// The server's side in the window: calls to run, and how the server started.
#[derive(Debug)]
pub(crate) struct Server {
    pub(crate) calls: mpsc::Receiver<Call>,
    /// The address served, or why there is none.
    pub(crate) state: Result<String, String>,
}

impl Server {
    /// Starts listening on localhost; calls wake `ctx`.
    pub(crate) fn start(ctx: &egui::Context) -> Self {
        let (sender, calls) = mpsc::channel();
        let port = port();
        let state = match tiny_http::Server::http(("127.0.0.1", port)) {
            Ok(server) => {
                let ctx = ctx.clone();
                std::thread::Builder::new()
                    .name("mcp".into())
                    .spawn(move || serve(&server, &sender, &ctx))
                    .map(|_| format!("http://127.0.0.1:{port}/mcp"))
                    .map_err(|e| e.to_string())
            }
            Err(e) => Err(format!(
                "port {port} is taken ({e}); another Petri Illustrator window may be serving"
            )),
        };
        Self { calls, state }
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

fn status(code: u16) -> tiny_http::Response<std::io::Empty> {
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
        .map_err(|_| "the window is closing".to_owned())?;
    ctx.request_repaint();
    result
        .recv_timeout(CALL_TIMEOUT)
        .map_err(|_| "the window did not answer in time".to_owned())?
}

/// Answers a JSON-RPC message or batch; `None` when nothing is to be sent back (notifications).
pub(crate) fn handle_text(
    text: &str,
    call: &dyn Fn(&str, Value) -> Result<Output, String>,
) -> Option<String> {
    let message: Value = match serde_json::from_str(text) {
        Ok(m) => m,
        Err(e) => {
            return Some(error(&Value::Null, -32700, &format!("parse error: {e}")).to_string());
        }
    };
    let reply = match message {
        Value::Array(batch) => {
            let replies: Vec<Value> = batch.iter().filter_map(|m| handle(m, call)).collect();
            (!replies.is_empty()).then_some(Value::Array(replies))
        }
        message => handle(&message, call),
    };
    reply.map(|r| r.to_string())
}

fn handle(message: &Value, call: &dyn Fn(&str, Value) -> Result<Output, String>) -> Option<Value> {
    let id = message.get("id")?.clone();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = asked
                .filter(|v| KNOWN_PROTOCOLS.contains(v))
                .unwrap_or(PROTOCOL);
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": {
                    "name": "petri-illustrator",
                    "title": "Petri Illustrator",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "instructions": crate::mcp_tools::INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": crate::mcp_tools::list() }),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(error(&id, -32602, "tools/call needs a name"));
            };
            if !crate::mcp_tools::exists(name) {
                return Some(error(&id, -32602, &format!("unknown tool `{name}`")));
            }
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            tool_result(call(name, arguments))
        }
        // Lists the server does not offer: empty, so clients that ask are content.
        "resources/list" => json!({ "resources": [] }),
        "prompts/list" => json!({ "prompts": [] }),
        _ => return Some(error(&id, -32601, &format!("unknown method `{method}`"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// A tool's result as MCP content; a failure is a result too, flagged as an error, so that the
/// assistant reads why.
fn tool_result(result: Result<Output, String>) -> Value {
    match result {
        Ok(Output::Json(value)) => json!({
            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_default() }],
        }),
        Ok(Output::Image { png, note }) => json!({
            "content": [
                { "type": "image", "data": base64(&png), "mimeType": "image/png" },
                { "type": "text", "text": note },
            ],
        }),
        Err(message) => json!({
            "content": [{ "type": "text", "text": message }],
            "isError": true,
        }),
    }
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * k)) as usize & 63]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `--mcp-stdio`: passes newline-delimited JSON-RPC messages between standard input and output
/// and the window's server.
pub(crate) fn bridge() -> std::io::Result<()> {
    let port = port();
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let text = relay(port, &line, &open_window);
        if !text.is_empty() {
            writeln!(stdout, "{text}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// The reply to one message, empty if it needs none. With no window, only a tool call opens one
/// (by `open`): a client greets the server and lists its tools as soon as it starts itself, and
/// is answered here.
fn relay(port: u16, line: &str, open: &dyn Fn()) -> String {
    if !listening(port) {
        if !calls_tool(line) {
            let no_window = |_: &str, _: Value| Err("no window is open".to_owned());
            return handle_text(line, &no_window).unwrap_or_default();
        }
        open();
        // Up to half a minute for the window to come up.
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(500));
            if listening(port) {
                break;
            }
        }
    }
    post(port, line).unwrap_or_else(|e| unreachable_window(line, port, &e))
}

/// Whether a window serves on `port`.
fn listening(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}

/// Whether a message, or one of a batch, calls a tool.
fn calls_tool(line: &str) -> bool {
    let calls = |m: &Value| m.get("method").and_then(Value::as_str) == Some("tools/call");
    match serde_json::from_str(line) {
        Ok(Value::Array(batch)) => batch.iter().any(calls),
        Ok(message) => calls(&message),
        Err(_) => false,
    }
}

/// An error reply to a request when the window cannot be reached; nothing for a notification.
fn unreachable_window(line: &str, port: u16, e: &std::io::Error) -> String {
    let id = serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|m| m.get("id").cloned());
    id.map(|id| {
        error(
            &id,
            -32000,
            &format!(
                "Petri Illustrator is not answering on port {port} ({e}). Open it, or check \
                 that nothing else uses the port."
            ),
        )
        .to_string()
    })
    .unwrap_or_default()
}

/// The window, as a program of its own that outlives the bridge.
fn open_window() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut command = std::process::Command::new(exe);
    command
        .arg(BACKGROUND_FLAG)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    let _ = command.spawn();
}

/// POSTs `body` to the window's server; the reply's body (empty for 202).
fn post(port: u16, body: &str) -> std::io::Result<String> {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(CALL_TIMEOUT + Duration::from_secs(10)))?;
    write!(
        stream,
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut reader = std::io::BufReader::new(stream);
    let mut status = String::new();
    reader.read_line(&mut status)?;
    let mut length = None;
    let mut chunked = false;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        let lower = header.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = v.trim().parse::<usize>().ok();
        }
        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
            chunked = true;
        }
    }
    let body = if chunked {
        let mut body = Vec::new();
        loop {
            let mut size = String::new();
            reader.read_line(&mut size)?;
            let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
            if n == 0 {
                break;
            }
            let mut chunk = vec![0; n + 2];
            reader.read_exact(&mut chunk)?;
            chunk.truncate(n);
            body.extend(chunk);
        }
        body
    } else if let Some(n) = length {
        let mut body = vec![0; n];
        reader.read_exact(&mut body)?;
        body
    } else {
        let mut body = Vec::new();
        reader.read_to_end(&mut body)?;
        body
    };
    let code = status.split_whitespace().nth(1).unwrap_or("");
    if code.starts_with('2') {
        Ok(String::from_utf8_lossy(&body).trim().to_owned())
    } else {
        Err(std::io::Error::other(format!("HTTP {}", status.trim())))
    }
}
