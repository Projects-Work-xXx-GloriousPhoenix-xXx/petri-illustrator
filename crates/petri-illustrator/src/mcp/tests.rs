//! Tests of [`super`].

use super::server::status;
use super::settings::Settings;
use super::{OFF, Output, PROTOCOL, RELEASE, Server, base64, handle_text, post, relay};
use serde_json::{Value, json};
use std::time::Duration;

fn no_window(_: &str, _: Value) -> Result<Output, String> {
    Ok(Output::Json(json!({ "ok": true })))
}

fn ask(message: Value) -> Value {
    serde_json::from_str(&handle_text(&message.to_string(), &no_window).unwrap()).unwrap()
}

#[test]
fn initialize_names_the_server_and_agrees_on_a_version() {
    let reply = ask(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-03-26", "capabilities": {} }
    }));
    let result = &reply["result"];
    assert_eq!(result["protocolVersion"], "2025-03-26");
    assert_eq!(result["serverInfo"]["name"], "petri-illustrator");
    let instructions = result["instructions"].as_str().unwrap();
    assert!(instructions.contains("get_model"));
    // The special arcs are never used without asking the user.
    assert!(instructions.contains("MUST ask the user"));
    let newer = ask(json!({
        "jsonrpc": "2.0", "id": 2, "method": "initialize",
        "params": { "protocolVersion": "2099-01-01" }
    }));
    assert_eq!(newer["result"]["protocolVersion"], PROTOCOL);
}

#[test]
fn notifications_get_no_reply_and_unknown_methods_an_error() {
    let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert_eq!(handle_text(&note.to_string(), &no_window), None);
    let reply = ask(json!({ "jsonrpc": "2.0", "id": 3, "method": "nothing" }));
    assert_eq!(reply["error"]["code"], -32601);
}

#[test]
fn tools_are_listed_with_schemas_and_called_through_the_window() {
    let list = ask(json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/list" }));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.len() >= 10);
    for tool in tools {
        assert_eq!(tool["inputSchema"]["type"], "object", "{}", tool["name"]);
        assert!(!tool["description"].as_str().unwrap().is_empty());
    }
    let reply = ask(json!({
        "jsonrpc": "2.0", "id": 5, "method": "tools/call",
        "params": { "name": "get_model", "arguments": {} }
    }));
    assert!(
        reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("ok")
    );
    let unknown = ask(json!({
        "jsonrpc": "2.0", "id": 6, "method": "tools/call",
        "params": { "name": "launch_rockets" }
    }));
    assert_eq!(unknown["error"]["code"], -32602);
}

#[test]
fn a_failed_tool_is_a_result_flagged_as_an_error() {
    let failing = |_: &str, _: Value| Err("no such place `P9`".to_owned());
    let text = handle_text(
        &json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call",
                     "params": { "name": "get_model" } })
        .to_string(),
        &failing,
    )
    .unwrap();
    let reply: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(reply["result"]["content"][0]["text"], "no such place `P9`");
}

#[test]
fn base64_matches_the_standard() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
}

#[test]
fn the_bridge_reaches_the_server_over_http() {
    let server = tiny_http::Server::http(("127.0.0.1", 0)).unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    std::thread::spawn(move || {
        for mut request in server.incoming_requests().take(2) {
            let mut body = String::new();
            request.as_reader().read_to_string(&mut body).unwrap();
            let response = match handle_text(&body, &no_window) {
                Some(text) => tiny_http::Response::from_string(text).boxed(),
                None => status(202).boxed(),
            };
            request.respond(response).unwrap();
        }
    });
    let reply = post(port, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).unwrap();
    assert_eq!(reply, r#"{"id":1,"jsonrpc":"2.0","result":{}}"#);
    let note = post(
        port,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    );
    assert_eq!(note.unwrap(), "");
}

#[test]
fn the_bridge_opens_a_window_for_a_tool_call_only() {
    let port = free_port();
    let opened = std::cell::Cell::new(0);
    let open = || {
        opened.set(opened.get() + 1);
        let server = tiny_http::Server::http(("127.0.0.1", port)).unwrap();
        std::thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let mut body = String::new();
                request.as_reader().read_to_string(&mut body).unwrap();
                let text = handle_text(&body, &no_window).unwrap_or_default();
                let _ = request.respond(tiny_http::Response::from_string(text));
            }
        });
    };
    let ask = |method: &str, params: Value| {
        let line = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        serde_json::from_str::<Value>(&relay(on(port), &line.to_string(), &open)).unwrap()
    };
    let hello = ask("initialize", json!({}));
    assert_eq!(hello["result"]["serverInfo"]["name"], "petri-illustrator");
    assert!(ask("tools/list", json!({}))["result"]["tools"].is_array());
    let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert_eq!(relay(on(port), note, &open), "");
    assert_eq!(opened.get(), 0);

    let reply = ask("tools/call", json!({ "name": "get_model" }));
    assert!(reply["result"]["isError"].is_null(), "{reply}");
    ask("tools/call", json!({ "name": "get_model" }));
    assert_eq!(opened.get(), 1);
}

/// A port nothing listens on.
fn free_port() -> u16 {
    let free = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    free.local_addr().unwrap().port()
}

fn on(port: u16) -> Settings {
    Settings { on: true, port }
}

const CALL: &str =
    r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_model"}}"#;

#[test]
fn the_bridge_opens_no_window_while_mcp_is_off() {
    let settings = Settings {
        on: false,
        port: free_port(),
    };
    let open = || panic!("a window was opened");
    let hello = r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#;
    assert!(relay(settings, hello, &open).contains("petri-illustrator"));
    let reply: Value = serde_json::from_str(&relay(settings, CALL, &open)).unwrap();
    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(reply["result"]["content"][0]["text"], OFF);
}

#[test]
fn settings_are_kept_in_a_file_and_nonsense_is_passed_over() {
    let folder = std::env::temp_dir().join(format!("petri-mcp-{}", std::process::id()));
    let file = folder.join("mcp.json");
    assert_eq!(Settings::read(&file), Settings::default());
    let chosen = Settings {
        on: false,
        port: 9000,
    };
    chosen.write(&file).unwrap();
    assert_eq!(Settings::read(&file), chosen);
    for text in ["", "{", r#"{"port":80}"#, r#"{"port":99999}"#] {
        std::fs::write(&file, text).unwrap();
        assert_eq!(Settings::read(&file), Settings::default(), "{text}");
    }
    std::fs::write(&file, r#"{"port":9000}"#).unwrap();
    assert_eq!(Settings::read(&file), on(9000));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_stopped_server_answers_who_waits_and_frees_its_port() {
    let ctx = eframe::egui::Context::default();
    let port = free_port();
    let server = Server::start(&ctx, port, RELEASE);
    assert!(server.state.is_ok(), "{:?}", server.state);
    // A call nobody runs: the window never takes it.
    let waiting = std::thread::spawn(move || post(port, CALL).unwrap());
    let call = server.calls.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(call.tool, "get_model");
    drop(call);
    assert!(waiting.join().unwrap().contains(OFF));
    server.stop();
    // At once again on the same port.
    let server = Server::start(&ctx, port, RELEASE);
    assert!(server.state.is_ok(), "{:?}", server.state);
    assert!(post(port, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).is_ok());
    server.stop();
}

#[test]
fn the_window_changes_port_and_turns_mcp_off() {
    let ctx = eframe::egui::Context::default();
    let mut app = crate::app::App::default();
    let ping = |port| post(port, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).is_ok();
    let (first, second) = (free_port(), free_port());
    app.set_mcp(&ctx, on(first));
    assert!(ping(first));
    app.set_mcp(&ctx, on(second));
    assert!(ping(second));
    assert_eq!(app.mcp_settings, on(second));
    // A port that is taken: the server at work goes on.
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    app.set_mcp(&ctx, on(taken.local_addr().unwrap().port()));
    assert_eq!(app.mcp_settings, on(second));
    assert!(ping(second));
    let off = Settings {
        on: false,
        port: second,
    };
    app.set_mcp(&ctx, off);
    assert!(app.mcp.is_none());
    assert_eq!(app.mcp_settings, off);
    // Nothing starts at the next start either, until it is turned on.
    app.start_mcp(&ctx);
    assert!(app.mcp.is_none());
    app.set_mcp(&ctx, on(second));
    assert!(ping(second));
}
