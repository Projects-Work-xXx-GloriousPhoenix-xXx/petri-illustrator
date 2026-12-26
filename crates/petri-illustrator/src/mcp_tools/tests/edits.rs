//! Batches of `edit_model`.

use super::super::index;
use super::{built, call, rev};
use crate::app::App;
use crate::diagram;
use petri_core::ObjectId;
use serde_json::json;

#[test]
fn a_batch_builds_objects_linked_by_a_reference() {
    let app = built();
    let net = app.document();
    assert_eq!(net.name, "Shop");
    assert_eq!(net.places.len(), 4);
    assert_eq!(net.objects.len(), 2);
    let out = net
        .places
        .iter()
        .position(|p| p.reference.is_some())
        .unwrap();
    assert_eq!(net.place_name(diagram::place_id(out)), "Queue");
    assert!(net.validate(&app.registry).is_ok());
}

#[test]
fn model_parameters_and_probabilities_are_set_bound_and_followed() {
    let mut app = built();
    let r = rev(&app);
    call(&mut app, "edit_model", json!({
            "expected_revision": r,
            "operations": [
                { "op": "set_model_parameter", "name": "mu", "value": 4.0 },
                { "op": "set_model_parameter", "name": "N", "value": 3 },
                { "op": "update", "item": "t1", "probability": 0.4, "bind": { "delay": "mu", "channels": "N" } },
                { "op": "update", "item": "p0", "bind": { "tokens": "N" } },
            ],
        }))
        .unwrap();
    let net = app.document();
    assert_eq!(
        net.transitions[1].delay,
        petri_core::Delay::Constant { value: 4.0 }
    );
    assert_eq!(net.transitions[1].channels, Some(3));
    assert!((net.transitions[1].probability - 0.4).abs() < 1e-12);
    assert_eq!(net.places[0].initial_tokens, 3);

    // A new value reaches every bound field; a rename keeps the bindings.
    let r = rev(&app);
    call(&mut app, "edit_model", json!({
            "expected_revision": r,
            "operations": [{ "op": "set_model_parameter", "name": "N", "value": 5, "rename": "machines" }],
        }))
        .unwrap();
    let model = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(model["parameters"][1]["name"], "machines");
    assert_eq!(model["places"][0]["tokens"], 5);
    assert_eq!(model["places"][0]["bind"]["tokens"], "machines");
    assert_eq!(model["transitions"][1]["channels"], 5);
    assert_eq!(model["transitions"][1]["bind"]["delay"], "mu");

    // Refused: an unknown parameter, a value that does not fit, a probability above 1.
    for op in [
        json!({ "op": "update", "item": "t0", "bind": { "priority": "nope" } }),
        json!({ "op": "set_model_parameter", "name": "machines", "value": 2.5 }),
        json!({ "op": "update", "item": "t0", "probability": 1.5 }),
    ] {
        let r = rev(&app);
        let err = call(
            &mut app,
            "edit_model",
            json!({ "expected_revision": r, "operations": [op] }),
        )
        .unwrap_err();
        assert!(err.contains("Nothing was changed"), "{err}");
    }

    // Removing a parameter frees its fields, which keep the value.
    let r = rev(&app);
    call(
        &mut app,
        "edit_model",
        json!({
            "expected_revision": r,
            "operations": [{ "op": "remove_model_parameter", "name": "machines" }],
        }),
    )
    .unwrap();
    let net = app.document();
    assert!(net.places[0].tokens_symbol.is_none());
    assert_eq!(net.places[0].initial_tokens, 5);
}

#[test]
fn objects_nest_and_not_inside_themselves() {
    let mut app = built();
    let r = rev(&app);
    call(
            &mut app,
            "edit_model",
            json!({
                "expected_revision": r,
                "operations": [
                    { "op": "add_object", "name": "Bank", "key": "$bank" },
                    { "op": "update", "item": "o0", "parent": "$bank" },
                    // An object is finished in the batch that makes it.
                    { "op": "add_object", "key": "$hall", "name": "Hall", "parent": "$bank" },
                    { "op": "add_place", "key": "$in", "name": "In", "object": "$hall", "x": 0, "y": 500 },
                    { "op": "add_transition", "key": "$go", "name": "Go", "object": "$hall", "x": 100, "y": 500 },
                    { "op": "add_place", "key": "$out", "name": "Out", "object": "$hall", "x": 200, "y": 500 },
                    { "op": "add_arc", "from": "$in", "to": "$go" },
                    { "op": "add_arc", "from": "$go", "to": "$out" },
                ],
            }),
        )
        .unwrap();
    let net = app.document();
    let bank = ObjectId(index(net.objects.len() - 2));
    assert_eq!(net.objects[0].parent, Some(bank));
    assert_eq!(net.objects[net.objects.len() - 1].parent, Some(bank));
    let model = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(model["objects"][0]["parent"], json!(format!("o{}", bank.0)));
    let r = rev(&app);
    let err = call(
        &mut app,
        "edit_model",
        json!({
            "expected_revision": r,
            "operations": [{ "op": "update", "item": format!("o{}", bank.0), "parent": "o0" }],
        }),
    )
    .unwrap_err();
    assert!(err.contains("cannot lie inside"), "{err}");
}

#[test]
fn arrange_lays_out_the_net_along_the_flow() {
    let mut app = built();
    let r = rev(&app);
    // Heap the server's nodes on one point, then arrange.
    call(
        &mut app,
        "edit_model",
        json!({
            "expected_revision": r,
            "operations": [
                { "op": "move", "items": ["p2"], "dx": -600, "dy": 300 },
                { "op": "arrange" },
            ],
        }),
    )
    .unwrap();
    let net = app.document();
    let x = |i: usize| net.places[i].position[0];
    // Queue, Serve, Done left to right; the generator before the server.
    assert!(x(1) < net.transitions[1].position[0]);
    assert!(net.transitions[1].position[0] < x(2));
    assert!(net.transitions[0].position[0] < x(1));
    for p in &net.places {
        assert_eq!(p.position[0] % 20.0, 0.0);
        assert_eq!(p.position[1] % 20.0, 0.0);
    }
    // An arc is not a node.
    let r = rev(&app);
    let err = call(
        &mut app,
        "edit_model",
        json!({
            "expected_revision": r,
            "operations": [{ "op": "arrange", "items": ["a0"] }],
        }),
    )
    .unwrap_err();
    assert!(err.contains("an arc"), "{err}");
}

#[test]
fn get_model_gives_ids_and_the_revision() {
    let mut app = built();
    let model = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(model["revision"], json!(rev(&app)));
    assert_eq!(model["places"][0]["id"], "p0");
    assert_eq!(model["objects"][1]["name"], "Server");
    assert_eq!(model["transitions"][0]["delay"]["law"], "exponential");
    let native = call(&mut app, "get_model", json!({ "format": "native" })).unwrap();
    assert_eq!(native["model"]["format"], "petri-illustrator");
}

#[test]
fn a_stale_or_failing_batch_changes_nothing() {
    let mut app = built();
    let before = app.document();
    let stale = call(
        &mut app,
        "edit_model",
        json!({
            "expected_revision": "0000000000000000",
            "operations": [{ "op": "rename_model", "name": "X" }],
        }),
    );
    assert!(stale.unwrap_err().contains("changed since"));
    let failing = call(
        &mut app,
        "edit_model",
        json!({
            "operations": [
                { "op": "rename_model", "name": "X" },
                { "op": "add_arc", "from": "Ready", "to": "Queue" },
            ],
        }),
    );
    let e = failing.unwrap_err();
    assert!(e.contains("operation 1 (add_arc)"), "{e}");
    assert!(
        e.contains("several") || e.contains("place and a transition"),
        "{e}"
    );
    assert_eq!(app.document(), before);
}

#[test]
fn arcs_across_objects_are_refused_with_the_way_to_do_it() {
    let mut app = built();
    let e = call(
        &mut app,
        "edit_model",
        json!({
            "operations": [{ "op": "add_arc", "from": "Ready", "to": "Serve" }],
        }),
    )
    .unwrap_err();
    assert!(e.contains("add_reference"), "{e}");
}

#[test]
fn removals_keep_later_ids_meaning_what_was_read() {
    let mut app = built();
    // p0 Ready, p1 Queue (with its reference), t1 Serve, p2 Done.
    let model = call(&mut app, "get_model", json!({})).unwrap();
    let done = model["places"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Done")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    call(
        &mut app,
        "edit_model",
        json!({
            "operations": [
                { "op": "remove", "items": ["p0"] },
                { "op": "update", "item": done, "tokens": 3 },
            ],
        }),
    )
    .unwrap();
    let net = app.document();
    let done = net.places.iter().find(|p| p.name == "Done").unwrap();
    assert_eq!(done.initial_tokens, 3);
    assert!(net.places.iter().all(|p| p.name != "Ready"));
}

#[test]
fn an_edit_is_one_undo_step() {
    let mut app = built();
    let before = app.document();
    call(
        &mut app,
        "edit_model",
        json!({
            "operations": [
                { "op": "update", "item": "Ready", "tokens": 5 },
                { "op": "move", "items": ["Server"], "dx": 100, "dy": 0 },
            ],
        }),
    )
    .unwrap();
    assert_ne!(app.document(), before);
    let undone = call(&mut app, "undo_model", json!({})).unwrap();
    assert_eq!(undone["steps"], 1);
    assert_eq!(app.document(), before);
}

#[test]
fn add_object_refuses_an_unfinished_object_and_changes_nothing() {
    let mut app = built();
    let before = app.document();
    let half = json!([
        { "op": "add_place", "key": "$a", "name": "A", "x": 0, "y": 300 },
        { "op": "add_transition", "key": "$t", "name": "T", "x": 100, "y": 300 },
        { "op": "add_arc", "from": "$a", "to": "$t", "kind": "information" },
        { "op": "add_object", "name": "Half", "members": ["$a", "$t"] },
    ]);
    let err = call(&mut app, "edit_model", json!({ "operations": half })).unwrap_err();
    assert!(
        err.contains("Half (made by add_object) is not a finished"),
        "{err}"
    );
    assert!(err.contains("T takes no tokens"), "{err}");
    assert!(err.contains("T puts no tokens out"), "{err}");
    assert_eq!(app.document(), before);
    let err = call(
        &mut app,
        "edit_model",
        json!({ "operations": [{ "op": "add_object", "name": "Empty" }] }),
    )
    .unwrap_err();
    assert!(err.contains("no places or transitions"), "{err}");
    // An object made and removed in one batch is not checked.
    call(
        &mut app,
        "edit_model",
        json!({ "operations": [
                { "op": "add_object", "key": "$o", "name": "Gone" },
                { "op": "remove", "items": ["$o"] },
            ] }),
    )
    .unwrap();
    assert_eq!(app.document().objects, before.objects);
}

#[test]
fn a_plain_net_has_no_objects_until_their_view_is_added() {
    let mut app = App::default();
    call(&mut app, "new_model", json!({ "name": "Plain" })).unwrap();
    let object = json!([
        { "op": "add_object", "key": "$o", "name": "O" },
        { "op": "add_place", "key": "$p", "name": "P", "x": 0, "y": 0, "object": "$o" },
        { "op": "add_transition", "key": "$t", "name": "T", "x": 100, "y": 0, "object": "$o" },
        { "op": "add_arc", "from": "$p", "to": "$t" },
        { "op": "add_arc", "from": "$t", "to": "$p" },
    ]);
    let refused = call(&mut app, "edit_model", json!({ "operations": object })).unwrap_err();
    assert!(refused.contains("plain Petri net"), "{refused}");
    assert!(app.document().places.is_empty());

    let view = |op: &str, view: &str| json!({ "operations": [{ "op": op, "view": view }] });
    // The boxes are of objects: their view first.
    assert!(call(&mut app, "edit_model", view("add_view", "folded")).is_err());
    assert!(call(&mut app, "edit_model", view("show_view", "objects")).is_err());
    call(&mut app, "edit_model", view("add_view", "objects")).unwrap();
    call(&mut app, "edit_model", json!({ "operations": object })).unwrap();
    let read = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(read["views"], json!(["net", "objects"]));
    assert_eq!(read["view"], json!("objects"));
    assert!(call(&mut app, "edit_model", view("remove_view", "objects")).is_err());
    call(&mut app, "edit_model", view("remove_view", "net")).unwrap();

    call(
        &mut app,
        "new_model",
        json!({ "kind": "objects", "discard_unsaved": true }),
    )
    .unwrap();
    let read = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(read["views"], json!(["objects"]));
}
