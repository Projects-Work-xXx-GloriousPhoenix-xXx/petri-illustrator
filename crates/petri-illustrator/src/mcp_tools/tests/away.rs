//! Tools beside the window, as it takes their calls.

use super::*;
use crate::app::Mode;
use crate::canvas::Drag;
use crate::mcp::Call;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

type Answer = Receiver<Result<Output, String>>;

fn ask(app: &mut App, tool: &str, arguments: Value) -> Answer {
    let (reply, answer) = channel();
    app.calls.push_back(Call {
        tool: tool.to_owned(),
        arguments,
        reply,
    });
    in_frame(|ctx| app.serve_mcp(ctx));
    answer
}

/// Frames until the call is answered.
fn answered(app: &mut App, answer: &Answer) -> Result<Output, String> {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        if app.receive_calls() {
            in_frame(|ctx| app.serve_mcp(ctx));
        }
        if let Ok(result) = answer.try_recv() {
            return result;
        }
        assert!(Instant::now() < until, "no answer");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn json_of(result: Result<Output, String>) -> Value {
    match result.unwrap() {
        Output::Json(v) => v,
        Output::Image { .. } => panic!("a picture"),
    }
}

const ADD: &str = r#"edit([#{op: "add_place", name: "New", x: 0, y: 300, object: "o0"}]);"#;

/// Waits as long as the tool works, without the window taking the result in.
fn ended(app: &mut App) {
    let until = Instant::now() + Duration::from_secs(60);
    while !app.receive_calls() {
        assert!(Instant::now() < until, "the tool goes on");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn the_window_goes_on_while_a_tool_works() {
    let mut app = built();
    // Minutes of work.
    let started = Instant::now();
    let answer = ask(&mut app, "simulate_model", json!({ "time": 1e9 }));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(app.away.is_some() && answer.try_recv().is_err());
    // Turned off, MCP does not wait for it either.
    app.away.take().unwrap().give_up("off");
    assert_eq!(answer.recv().unwrap(), Err("off".to_owned()));
}

#[test]
fn a_change_is_one_step_and_its_revision_that_of_the_window() {
    let mut app = built();
    let before = app.document();
    let answer = ask(
        &mut app,
        "run_script",
        json!({ "script": format!("{ADD} {ADD}") }),
    );
    assert_eq!(app.document(), before, "not yet");
    let result = json_of(answered(&mut app, &answer));
    assert_eq!(app.document().places.len(), before.places.len() + 2);
    assert_eq!(result["revision"], json!(rev(&app)));
    let read = ask(&mut app, "get_model", json!({}));
    let read = json_of(answered(&mut app, &read));
    assert_eq!(read["revision"], json!(rev(&app)));
    assert_eq!(read["unsaved"], json!(true));
    assert!(app.step_history(false));
    assert_eq!(app.document(), before);
}

#[test]
fn what_the_user_did_meanwhile_stays() {
    let mut app = built();
    let places = app.document().places.len();
    let answer = ask(&mut app, "run_script", json!({ "script": ADD }));
    ended(&mut app);
    app.change_document(|net| net.name = "Mine".to_owned());
    json_of(answered(&mut app, &answer));
    let document = app.document();
    assert_eq!(document.name, "Mine");
    assert_eq!(document.places.len(), places + 1, "added once");

    // A batch made for the net as it was is refused, as ever.
    let old = rev(&app);
    let rename = json!([{ "op": "rename_model", "name": "Theirs" }]);
    let args = json!({ "expected_revision": old, "operations": rename });
    let answer = ask(&mut app, "edit_model", args);
    ended(&mut app);
    app.change_document(|net| net.name = "Mine again".to_owned());
    let error = answered(&mut app, &answer).unwrap_err();
    assert!(error.contains("changed since revision"), "{error}");
    assert_eq!(app.document().name, "Mine again");

    // Even one who never stops changing it does not keep the tool from its turn.
    let answer = ask(&mut app, "run_script", json!({ "script": ADD }));
    for k in 0..3 {
        ended(&mut app);
        app.change_document(|net| net.name = format!("Name {k}"));
        in_frame(|ctx| app.serve_mcp(ctx));
    }
    assert!(answer.try_recv().unwrap().is_ok());
    assert_eq!(app.document().name, "Name 2");
    assert_eq!(app.document().places.len(), places + 2);
}

#[test]
fn a_change_waits_for_the_end_of_a_drag_but_not_of_moving_over_the_canvas() {
    let mut app = built();
    let places = app.document().places.len();
    let answer = ask(&mut app, "run_script", json!({ "script": ADD }));
    ended(&mut app);
    app.drag = Some(Drag::Move {
        grabbed: diagram::Node::Place(diagram::place_id(0)),
        origin: egui::Pos2::ZERO,
    });
    in_frame(|ctx| app.serve_mcp(ctx));
    assert_eq!(app.document().places.len(), places);
    app.drag = Some(Drag::Pan);
    in_frame(|ctx| app.serve_mcp(ctx));
    assert!(answer.try_recv().unwrap().is_ok());
    assert_eq!(app.document().places.len(), places + 1);
}

#[test]
fn a_change_does_not_go_into_another_net() {
    let mut app = built();
    let answer = ask(&mut app, "run_script", json!({ "script": ADD }));
    ended(&mut app);
    // Even one that looks the same.
    app.load_new(app.document());
    let before = app.document();
    let error = answered(&mut app, &answer).unwrap_err();
    assert!(error.contains("another net"), "{error}");
    assert_eq!(app.document(), before);
}

#[test]
fn a_run_goes_on_while_the_net_is_read_and_stops_when_it_is_changed() {
    let mut app = built();
    app.set_mode(Mode::Simulate);
    let answer = ask(&mut app, "get_model", json!({}));
    answered(&mut app, &answer).unwrap();
    assert_eq!(app.mode, Mode::Simulate);
    let answer = ask(&mut app, "run_script", json!({ "script": ADD }));
    answered(&mut app, &answer).unwrap();
    assert_eq!(app.mode, Mode::Edit);
}

#[test]
fn a_picture_is_that_of_the_window() {
    let mut app = built();
    let args = json!({ "view": "model" });
    let answer = ask(&mut app, "render_model", args.clone());
    let beside = answered(&mut app, &answer).unwrap();
    let within = in_frame(|ctx| app.run_tool(ctx, "render_model", &args)).unwrap();
    assert!(beside == within);
}

#[test]
fn a_template_kept_beside_the_window_is_in_its_library() {
    let mut app = built();
    let args = json!({ "object": "o0", "name": "Source", "library": true });
    let answer = ask(&mut app, "make_template", args);
    let result = answered(&mut app, &answer);
    assert!(result.is_ok(), "{result:?}");
    assert!(app.library.iter().any(|t| t.name == "Source"));
}
