//! How things are drawn, set by the tools.

use super::{built, call, rev};
use crate::app::App;
use petri_core::View;
use serde_json::{Value, json};

#[test]
fn arcs_are_coloured() {
    let mut app = App::default();
    let edit = |app: &mut App, ops: Value| {
        let args = json!({ "expected_revision": rev(app), "operations": ops });
        call(app, "edit_model", args)
    };
    edit(
        &mut app,
        json!([
            { "op": "add_place", "key": "p", "x": 0, "y": 0 },
            { "op": "add_transition", "key": "t", "x": 100, "y": 0, "fill": "#2e9e4f" },
            { "op": "update", "item": "p", "color": "#e07b00" },
            { "op": "add_arc", "from": "p", "to": "t", "color": "#10A0ff" },
            { "op": "add_arc", "key": "$back", "from": "t", "to": "p" },
            { "op": "update", "item": "$back", "color": "#888", "order": 2 },
        ]),
    )
    .unwrap();
    let net = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(net["arcs"][0]["color"], "#10a0ff");
    assert_eq!(net["places"][0]["color"], "#e07b00");
    assert_eq!(net["places"][0].get("fill"), None);
    assert_eq!(net["transitions"][0]["fill"], "#2e9e4f");
    assert_eq!(net["arcs"][1]["color"], "#888888");
    assert_eq!(net["arcs"][1]["order"], 2);
    assert_eq!(net["arcs"][0].get("order"), None);
    edit(
        &mut app,
        json!([{ "op": "update", "item": "a0", "color": null }]),
    )
    .unwrap();
    let net = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(net["arcs"][0].get("color"), None);
    for (item, color, why) in [("a0", "red", "#rrggbb"), ("t0", "red", "#rrggbb")] {
        let ops = json!([{ "op": "update", "item": item, "color": color }]);
        assert!(edit(&mut app, ops).unwrap_err().contains(why));
    }
}

#[test]
fn a_crossing_gets_a_style_of_its_own() {
    let mut app = App::default();
    let edit = |app: &mut App, ops: Value| {
        let args = json!({ "expected_revision": rev(app), "operations": ops });
        call(app, "edit_model", args)
    };
    let node =
        |op: &str, key: &str, x: i32, y: i32| json!({ "op": op, "key": key, "x": x, "y": y });
    let ops = json!([
        node("add_place", "p", 0, 0),
        node("add_place", "q", 0, 200),
        node("add_transition", "t", 300, 200),
        node("add_transition", "u", 300, 0),
        { "op": "add_arc", "key": "a", "from": "p", "to": "t" },
        { "op": "add_arc", "key": "b", "from": "q", "to": "u" },
        { "op": "add_arc", "from": "t", "to": "q" },
        { "op": "crossing", "lines": ["a", "b"], "style": "crosses", "size": 12 },
    ]);
    edit(&mut app, ops).unwrap();
    let net = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(net["crossings"][0]["style"], "crosses");
    assert_eq!(net["lines_cross"]["count"], 1);
    assert_eq!(net["crossings"][0]["size"], 12.0);
    assert_eq!(net["crossings"][0]["at"][1], 100.0);
    for (lines, style, why) in [
        (json!(["a1", "a0"]), "star", "hollow dots"),
        (json!(["a0", "a2"]), "plain", "do not cross"),
        (json!(["a0", "t0"]), "plain", "no line"),
    ] {
        let ops = json!([{ "op": "crossing", "lines": lines, "style": style }]);
        let error = edit(&mut app, ops).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
    let ops = json!([{ "op": "crossing", "lines": ["a1", "a0"], "at": [150, 90], "style": null, "size": null }]);
    edit(&mut app, ops).unwrap();
    let net = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(net.get("crossings"), None);
}

/// The scheme of links is drawn in every view; without objects the error says why.
#[test]
fn how_things_are_drawn_is_set_view_by_view() {
    let mut app = built();
    let edit = |app: &mut App, ops: Value| {
        let args = json!({ "expected_revision": rev(app), "operations": ops });
        call(app, "edit_model", args)
    };
    edit(
        &mut app,
        json!([
            { "op": "update", "item": "t1", "orientation": "horizontal", "label": "east" },
            { "op": "update", "item": "a2", "bends": [[440, 60], [470, 60]] },
            { "op": "update", "item": "p3", "line": { "bends": [[300, 80]], "color": "#10a0ff" } },
            { "op": "add_view", "view": "net" },
        ]),
    )
    .unwrap();
    // The view of the net starts alike, then goes its own way.
    let net = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(net["transitions"][1]["orientation"], "horizontal");
    assert_eq!(
        net["arcs"][2]["bends"],
        json!([[440.0, 60.0], [470.0, 60.0]])
    );
    edit(
        &mut app,
        json!([
            { "op": "update", "item": "t1", "orientation": "vertical", "label": "south" },
            { "op": "update", "item": "a2", "bends": [] },
        ]),
    )
    .unwrap();
    assert!(
        edit(
            &mut app,
            json!([{ "op": "update", "item": "p3", "line": { "bends": [] } }])
        )
        .unwrap_err()
        .contains("no links")
    );
    edit(&mut app, json!([{ "op": "show_view", "view": "objects" }])).unwrap();
    let net = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(net["transitions"][1]["orientation"], "horizontal");
    assert_eq!(net["transitions"][1]["label"], "east");
    assert_eq!(
        net["arcs"][2]["bends"],
        json!([[440.0, 60.0], [470.0, 60.0]])
    );
    assert_eq!(net["places"][3]["line"]["bends"], json!([[300.0, 80.0]]));
    assert_eq!(net["places"][3]["line"]["color"], "#10a0ff");

    // The transition moves alone: the bends stay where they were put.
    edit(
        &mut app,
        json!([{ "op": "move", "items": ["t1"], "dx": 20, "dy": 40 }]),
    )
    .unwrap();
    let net = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(
        net["arcs"][2]["bends"],
        json!([[440.0, 60.0], [470.0, 60.0]])
    );

    for (op, why) in [
        (
            json!({ "op": "update", "item": "p0", "orientation": "vertical" }),
            "not for p0",
        ),
        (
            json!({ "op": "update", "item": "t0", "label": "up" }),
            "north-east",
        ),
        (
            json!({ "op": "update", "item": "p0", "line": {} }),
            "not for p0",
        ),
        (
            json!({ "op": "update", "item": "o0", "color": "#888" }),
            "not for o0",
        ),
        (
            json!({ "op": "update", "item": "o0", "size": [200, 100] }),
            "folded view",
        ),
        (
            json!({ "op": "update", "item": "a2", "bends": [[1]] }),
            "list of points",
        ),
        (
            json!({ "op": "update", "item": "p3", "line": { "from": { "side": "top", "along": 0 } } }),
            "at a place",
        ),
    ] {
        let e = edit(&mut app, json!([op])).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn boxes_and_the_ends_of_their_lines_are_set_in_the_folded_view() {
    let mut app = built();
    let edit = |app: &mut App, ops: Value| {
        let args = json!({ "expected_revision": rev(app), "operations": ops });
        call(app, "edit_model", args)
    };
    let shown = |app: &mut App| call(app, "get_model", json!({})).unwrap();
    edit(&mut app, json!([{ "op": "add_view", "view": "folded" }])).unwrap();
    let before = shown(&mut app)["objects"][0]["box"].clone();
    // Where the program put the ends is told too.
    let port = |net: &Value, o: usize| net["objects"][o]["ports"][0].clone();
    let net = shown(&mut app);
    let facing = [port(&net, 0), port(&net, 1)];
    let mut ends: Vec<&str> = (facing.iter())
        .map(|p| p["lines"][0]["end"].as_str().unwrap())
        .collect();
    ends.sort_unstable();
    assert_eq!(ends, ["from", "to"], "{facing:?}");
    let from = json!({ "side": "bottom", "along": 20.0 });
    edit(
        &mut app,
        json!([
            { "op": "update", "item": "o0", "size": [300, 160] },
            { "op": "update", "item": "p3", "line": { "from": from, "bends": [[200, 300]] } },
        ]),
    )
    .unwrap();
    let net = shown(&mut app);
    let after = &net["objects"][0]["box"];
    assert_eq!(after["left"], before["left"]);
    assert_eq!(after["top"], before["top"]);
    assert_eq!(
        (&after["width"], &after["height"]),
        (&json!(300.0), &json!(160.0))
    );
    assert_eq!(
        net["places"][3]["line"],
        json!({ "from": from, "bends": [[200.0, 300.0]] })
    );
    let moved = (0..2).map(|o| port(&net, o)).find(|p| p["place"] == "p3");
    let moved = moved.unwrap();
    assert_eq!(
        (&moved["side"], &moved["along"]),
        (&from["side"], &from["along"])
    );
    // Fields left out stay.
    edit(
        &mut app,
        json!([
            { "op": "update", "item": "p3", "line": { "bends": [] } },
            { "op": "update", "item": "o0", "size": null },
        ]),
    )
    .unwrap();
    let net = shown(&mut app);
    assert!(net["places"][3]["line"]["from"].is_object());
    assert_eq!(net["objects"][0]["box"], before);
    let hidden = json!([{ "op": "update", "item": "a0", "bends": [[1, 1]] }]);
    assert!(edit(&mut app, hidden).unwrap_err().contains("folded"));
}

#[test]
fn links_are_drawn_whatever_view_is_shown() {
    let mut app = built();
    for view in View::ALL {
        crate::views::show(&mut app.net, view);
        let drawn = call(&mut app, "render_model", json!({ "view": "links" }));
        assert!(drawn.is_ok(), "{view:?}: {drawn:?}");
    }
    let empty = call(
        &mut App::default(),
        "render_model",
        json!({ "view": "links" }),
    );
    assert!(empty.unwrap_err().contains("no Petri objects"));
}

#[test]
fn where_an_arc_meets_its_nodes_is_set_and_given_back() {
    let mut app = built();
    let mut edit = |ends: Value| {
        let ops = json!([{ "op": "update", "item": "a2", "ends": ends }]);
        let args = json!({ "expected_revision": rev(&app), "operations": ops });
        call(&mut app, "edit_model", args)?;
        let net = call(&mut app, "get_model", json!({}))?;
        Ok::<_, String>(net["arcs"][2].get("ends").cloned())
    };
    // A point off the edge goes to the nearest one of it.
    let set = edit(json!({ "from": [-30, 10] })).unwrap().unwrap();
    let from: [f32; 2] = serde_json::from_value(set["from"].clone()).unwrap();
    assert!(from[0] < 0.0 && set["to"].is_null(), "{set}");
    assert!(edit(json!({ "to": [0, 18] })).unwrap().unwrap()["from"].is_array());
    assert!(
        edit(json!({ "to": "top" }))
            .unwrap_err()
            .contains("[dx, dy]")
    );
    assert!(edit(json!({ "place": [0, 18] })).is_err());
    assert_eq!(edit(json!({ "from": null, "to": null })).unwrap(), None);
}

/// Two arcs down and two across: four crossings, styled at once, by one line, and by none.
#[test]
fn all_crossings_are_styled_by_one_operation() {
    let mut app = App::default();
    let mut ops = Vec::new();
    for i in [1, 2] {
        let at = i * 100;
        ops.push(json!({ "op": "add_place", "key": format!("p{i}"), "x": at, "y": 0 }));
        ops.push(json!({ "op": "add_transition", "key": format!("t{i}"), "x": at, "y": 300 }));
        ops.push(json!({ "op": "add_arc", "from": format!("p{i}"), "to": format!("t{i}") }));
        ops.push(json!({ "op": "add_place", "key": format!("q{i}"), "x": 0, "y": at }));
        ops.push(json!({ "op": "add_transition", "key": format!("u{i}"), "x": 300, "y": at }));
        ops.push(json!({ "op": "add_arc", "from": format!("q{i}"), "to": format!("u{i}") }));
    }
    let edit = |app: &mut App, ops: Value| {
        let args = json!({ "expected_revision": rev(app), "operations": ops });
        call(app, "edit_model", args)
    };
    edit(&mut app, json!(ops)).unwrap();
    let styled = |app: &mut App| {
        let net = call(app, "get_model", json!({ "all_crossings": true })).unwrap();
        assert_eq!(net["lines_cross"]["count"], 4);
        assert_eq!(net["lines_cross"]["at"].as_array().unwrap().len(), 4);
        net["crossings"].as_array().map_or(0, Vec::len)
    };
    edit(
        &mut app,
        json!([{ "op": "crossing", "lines": ["a0"], "style": "dots" }]),
    )
    .unwrap();
    assert_eq!(styled(&mut app), 2);
    edit(&mut app, json!([{ "op": "crossing", "style": "hops" }])).unwrap();
    assert_eq!(styled(&mut app), 4);
    edit(&mut app, json!([{ "op": "crossing", "style": null }])).unwrap();
    assert_eq!(styled(&mut app), 0);
    for lines in [json!(["a0", "a1", "a2"]), json!([])] {
        let ops = json!([{ "op": "crossing", "lines": lines, "style": "hops" }]);
        assert!(edit(&mut app, ops).unwrap_err().contains("two lines"));
    }
}

#[test]
fn the_view_of_the_window_is_read_and_changed() {
    let mut app = App::default();
    let before = call(&mut app, "change_view", json!({})).unwrap();
    assert_eq!(before["crossings"]["arcs"]["style"], app.crossings.id());
    let wrong = json!({ "crossings": "dots", "crossing_size": 99 });
    assert!(call(&mut app, "change_view", wrong).is_err());
    assert_eq!(call(&mut app, "change_view", json!({})).unwrap(), before);
    let args = json!({ "crossings": "dots", "link_crossing_size": 12, "links": true });
    let after = call(&mut app, "change_view", args).unwrap();
    assert_eq!(after["crossings"]["arcs"]["style"], "dots");
    assert_eq!(after["crossings"]["links"]["size"], 12.0);
    assert_eq!(
        after["crossings"]["links"]["style"],
        before["crossings"]["links"]["style"]
    );
    assert!(app.show_links);
}
