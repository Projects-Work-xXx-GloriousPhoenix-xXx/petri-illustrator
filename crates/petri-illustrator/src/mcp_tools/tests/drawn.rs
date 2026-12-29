//! Copies of objects ×N in the view of the net.

use super::{call, rev};
use crate::app::App;
use serde_json::{Value, json};

fn edit(app: &mut App, ops: Value) -> Result<Value, String> {
    let args = json!({ "expected_revision": rev(app), "operations": ops });
    call(app, "edit_model", args)
}

fn read(app: &mut App) -> Value {
    call(app, "get_model", json!({})).unwrap()
}

/// A port ×2: a packet (p0) sent (t0) to an output of each copy's own (p1, p2, by p3), and from
/// there back out by t1.
fn ports() -> App {
    let mut app = App::default();
    let ops = json!([
        { "op": "add_view", "view": "objects" },
        { "op": "add_place", "key": "packet", "name": "Packet", "tokens": 1, "x": 0, "y": 0 },
        { "op": "add_transition", "key": "send", "name": "Send", "x": 100, "y": 0,
          "label": "south", "orientation": "horizontal" },
        { "op": "add_place", "key": "one", "name": "Out 1", "x": 200, "y": 200 },
        { "op": "add_place", "key": "two", "name": "Out 2", "x": 300, "y": 200 },
        { "op": "add_object", "key": "port", "name": "Port", "members": ["packet", "send"], "count": 2 },
        { "op": "add_reference", "key": "out", "object": "port", "place": "one", "x": 200, "y": 0 },
        { "op": "add_arc", "key": "in", "from": "packet", "to": "send" },
        { "op": "add_arc", "from": "send", "to": "out",
          "bends": [[100, 60], [200, 60]], "color": "#205080", "order": 3 },
        { "op": "link", "reference": "out", "places": ["one", "two"] },
    ]);
    edit(&mut app, ops).unwrap();
    app
}

#[test]
fn an_arc_and_nodes_are_added_with_their_looks() {
    let mut app = ports();
    let net = read(&mut app);
    assert_eq!(
        net["arcs"][1]["bends"],
        json!([[100.0, 60.0], [200.0, 60.0]])
    );
    assert_eq!(net["arcs"][1]["color"], "#205080");
    assert_eq!(net["arcs"][1]["order"], 3);
    assert_eq!(net["transitions"][0]["label"], "south");
    assert_eq!(net["transitions"][0]["orientation"], "horizontal");
    let ops = json!([{ "op": "add_place", "x": 0, "y": 400, "bends": [] }]);
    assert!(edit(&mut app, ops).unwrap_err().contains("not for p"));
}

#[test]
fn one_copy_is_drawn_its_own_way() {
    let mut app = ports();
    assert_eq!(read(&mut app)["transitions"][0].get("drawn"), None);
    let ops = json!([{ "op": "update", "item": "t0#2", "x": 5 }]);
    assert!(
        edit(&mut app, ops)
            .unwrap_err()
            .contains("only in the net view")
    );

    let ops = json!([
        { "op": "add_view", "view": "net" },
        { "op": "update", "item": "t0#2", "x": 400, "y": -100, "name": "Send 1–2",
          "orientation": "vertical", "label": "north", "fill": "#ff0000" },
        { "op": "update", "item": "p0#2", "x": 400, "y": -200 },
        { "op": "update", "item": "a1#2", "bends": [[440, -100]], "color": "#ff0000",
          "ends": { "from": [6, 10] } },
        { "op": "move", "items": ["o0#1"], "dx": 0, "dy": 40 },
    ]);
    edit(&mut app, ops).unwrap();
    let net = read(&mut app);
    let sent = &net["transitions"][0]["drawn"];
    assert_eq!(sent[0]["id"], "t0#1");
    assert_eq!(sent[0]["name"], "Send 1");
    assert_eq!(
        (&sent[0]["x"], &sent[0]["y"]),
        (&json!(100.0), &json!(40.0))
    );
    assert_eq!(sent[1]["name"], "Send 1–2");
    assert_eq!(
        (&sent[1]["x"], &sent[1]["y"]),
        (&json!(400.0), &json!(-100.0))
    );
    assert_eq!(sent[1]["orientation"], "vertical");
    assert_eq!(sent[1]["label"], "north");
    assert_eq!(
        (sent[0].get("fill"), &sent[1]["fill"]),
        (None, &json!("#ff0000"))
    );
    let out = &net["arcs"][1]["drawn"];
    assert_eq!((&out[0]["to"], &out[1]["to"]), (&json!("p1"), &json!("p2")));
    assert_eq!(out[1]["bends"], json!([[440.0, -100.0]]));
    assert_eq!(out[0].get("ends"), None);
    assert_eq!(out[1]["ends"], json!({ "from": [6.0, 10.0], "to": null }));
    assert_eq!(
        (&out[0]["color"], &out[1]["color"]),
        (&json!("#205080"), &json!("#ff0000"))
    );
    // The model is the same, and so is its drawing in the other view.
    assert_eq!(net["transitions"].as_array().unwrap().len(), 1);
    edit(&mut app, json!([{ "op": "show_view", "view": "objects" }])).unwrap();
    let net = read(&mut app);
    assert_eq!(net["transitions"][0]["x"], 100.0);
    assert_eq!(net["transitions"][0]["y"], 0.0);
    assert_eq!(net["arcs"][1]["color"], "#205080");
}

#[test]
fn what_is_of_all_the_copies_is_not_of_one() {
    let mut app = ports();
    edit(&mut app, json!([{ "op": "add_view", "view": "net" }])).unwrap();
    for (op, why) in [
        (
            json!({ "op": "update", "item": "t0", "x": 1 }),
            "t0#1 to t0#2",
        ),
        (
            json!({ "op": "update", "item": "t0#1", "priority": 1 }),
            "not of one copy",
        ),
        (
            json!({ "op": "update", "item": "t0#3", "x": 1 }),
            "there are 2 of t0",
        ),
        (
            json!({ "op": "update", "item": "o0#1", "name": "A" }),
            "is an object",
        ),
        (
            json!({ "op": "move", "items": ["o0#5"], "dx": 1 }),
            "no copy 5",
        ),
        (
            json!({ "op": "update", "item": "p3#1", "x": 1 }),
            "a reference",
        ),
        (
            json!({ "op": "crossing", "lines": ["a0", "a1#1"], "style": "dots" }),
            "say which",
        ),
    ] {
        let error = edit(&mut app, json!([op])).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
    // All of them at once, those with looks of their own too; and the net itself.
    let ops = json!([
        { "op": "update", "item": "a1#1", "color": "#ff0000" },
        { "op": "update", "item": "a1", "color": "#00ff00" },
        { "op": "update", "item": "t0", "priority": 4, "label": "west" },
        { "op": "update", "item": "p1", "x": 700 },
    ]);
    edit(&mut app, ops).unwrap();
    let net = read(&mut app);
    for copy in net["arcs"][1]["drawn"].as_array().unwrap() {
        assert_eq!(copy["color"], "#00ff00");
    }
    for copy in net["transitions"][0]["drawn"].as_array().unwrap() {
        assert_eq!(copy["label"], "west");
    }
    assert_eq!(net["transitions"][0]["priority"], 4);
    assert_eq!(net["places"][1]["x"], 700.0);
}

#[test]
fn copies_are_arranged_and_their_crossings_styled() {
    let mut app = ports();
    let ops = json!([
        { "op": "add_view", "view": "net" },
        { "op": "arrange" },
        { "op": "update", "item": "p0#1", "x": 0, "y": 0 },
        { "op": "update", "item": "t0#1", "x": 200, "y": 200 },
        { "op": "update", "item": "p0#2", "x": 0, "y": 200 },
        { "op": "update", "item": "t0#2", "x": 200, "y": 0 },
        { "op": "crossing", "lines": ["a0#1", "a0#2"], "style": "crosses" },
    ]);
    edit(&mut app, ops).unwrap();
    let net = read(&mut app);
    assert_eq!(net["crossings"][0]["style"], "crosses");
    assert_eq!(net["crossings"][0]["at"], json!([100.0, 100.0]));
    let mut lines: Vec<&str> = (net["crossings"][0]["lines"].as_array().unwrap().iter())
        .filter_map(Value::as_str)
        .collect();
    lines.sort_unstable();
    assert_eq!(lines, ["a0#1", "a0#2"]);
}
