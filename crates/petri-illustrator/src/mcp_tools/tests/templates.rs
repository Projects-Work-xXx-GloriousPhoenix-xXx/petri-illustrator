//! Templates by the tools.

use super::super::index;
use super::{built, call};
use crate::app::App;
use crate::diagram;
use crate::diagram::Node;
use petri_core::{Delay, ObjectId, View};
use serde_json::{Value, json};

#[test]
fn an_unfinished_object_makes_no_template() {
    let mut app = built();
    // Finished when made, then unfinished by a later batch.
    let made = call(
        &mut app,
        "edit_model",
        json!({
            "operations": [
                { "op": "add_place", "key": "$a", "name": "A", "x": 0, "y": 300 },
                { "op": "add_transition", "key": "$t", "name": "T", "x": 100, "y": 300 },
                { "op": "add_place", "key": "$b", "name": "B", "x": 200, "y": 300 },
                { "op": "add_arc", "key": "$in", "from": "$a", "to": "$t" },
                { "op": "add_arc", "key": "$out", "from": "$t", "to": "$b" },
                { "op": "add_object", "name": "Half", "members": ["$a", "$t", "$b"] },
            ],
        }),
    )
    .unwrap();
    let (a, t, arcs) = (
        made["created"]["$a"].clone(),
        made["created"]["$t"].clone(),
        [
            made["created"]["$in"].clone(),
            made["created"]["$out"].clone(),
        ],
    );
    call(
        &mut app,
        "edit_model",
        json!({
            "operations": [
                { "op": "remove", "items": arcs },
                { "op": "add_arc", "from": a, "to": t, "kind": "information" },
            ],
        }),
    )
    .unwrap();
    let refused = call(&mut app, "make_template", json!({ "object": "Half" })).unwrap_err();
    assert!(refused.contains("T takes no tokens"), "{refused}");
    assert!(refused.contains("T puts no tokens out"), "{refused}");
    assert!(app.document().template("Half").is_none());
}

#[test]
fn a_template_of_instances_is_made_and_placed() {
    let mut app = built();
    call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
    call(
        &mut app,
        "insert_template",
        json!({ "template": "Server", "x": 500, "y": 300 }),
    )
    .unwrap();
    call(
        &mut app,
        "edit_model",
        json!({
            "operations": [
                { "op": "add_object", "key": "$hall", "name": "Hall" },
                { "op": "update", "item": "o1", "parent": "$hall" },
                { "op": "update", "item": "o2", "parent": "$hall" },
            ],
        }),
    )
    .unwrap();
    let made = call(
        &mut app,
        "make_template",
        json!({ "object": "Hall", "library": true }),
    )
    .unwrap();
    assert_eq!(made["template"], "Hall");
    call(
        &mut app,
        "insert_template",
        json!({ "template": "Hall", "x": 0, "y": 800 }),
    )
    .unwrap();
    let net = app.document();
    net.validate(&petri_core::ArcKindRegistry::with_builtins())
        .unwrap();
    let count = |t: &str| {
        net.objects
            .iter()
            .filter(|o| o.template.as_deref() == Some(t))
            .count()
    };
    assert_eq!(count("Hall"), 2);
    assert_eq!(count("Server"), 4);
    // The library keeps the hall with what it is made of.
    assert!(app.library.iter().any(|t| t.name == "Server"));
    assert!(app.library.iter().any(|t| t.name == "Hall"));
    let model = call(&mut app, "get_model", json!({})).unwrap();
    let parents = model["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["template"] == "Server" && !o["parent"].is_null())
        .count();
    assert_eq!(parents, 4);
}

#[test]
fn a_composite_template_is_built_and_parameterized_over_mcp() {
    let mut app = built();
    call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
    call(
        &mut app,
        "edit_model",
        json!({
            "operations": [
                { "op": "add_object", "key": "$hall", "name": "Hall" },
                { "op": "update", "item": "o1", "parent": "$hall" },
            ],
        }),
    )
    .unwrap();
    call(&mut app, "make_template", json!({ "object": "Hall" })).unwrap();
    // A second server goes into the hall's template, and every hall gets it.
    call(
        &mut app,
        "insert_template",
        json!({ "template": "Server", "into": "Hall", "x": 0, "y": 300 }),
    )
    .unwrap();
    let err = call(
        &mut app,
        "insert_template",
        json!({ "template": "Hall", "into": "Server", "x": 0, "y": 0 }),
    )
    .unwrap_err();
    assert!(err.contains("inside itself"), "{err}");
    // An object of the template's own, with a place in it.
    call(
            &mut app,
            "edit_model",
            json!({
                "template": "Hall",
                "operations": [
                    { "op": "add_object", "key": "$desk", "name": "Desk" },
                    { "op": "add_place", "key": "$forms", "name": "Forms", "object": "$desk", "x": 0, "y": 600 },
                    { "op": "add_transition", "key": "$fill", "name": "Fill", "object": "$desk", "x": 100, "y": 600 },
                    { "op": "add_place", "key": "$filled", "name": "Filled", "object": "$desk", "x": 200, "y": 600 },
                    { "op": "add_arc", "from": "$forms", "to": "$fill" },
                    { "op": "add_arc", "from": "$fill", "to": "$filled" },
                ],
            }),
        )
        .unwrap();
    let model = call(&mut app, "get_model", json!({ "template": "Hall" })).unwrap();
    let serves: Vec<String> = model["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["name"] == "Serve")
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(serves.len(), 2);
    // The nodes of a server inside the template come from the server's template.
    let err = call(
        &mut app,
        "edit_model",
        json!({
            "template": "Hall",
            "operations": [{ "op": "update", "item": serves[0], "name": "Other" }],
        }),
    )
    .unwrap_err();
    assert!(err.contains("edit the template instead"), "{err}");
    call(&mut app, "edit_model", json!({
            "template": "Hall",
            "operations": [{ "op": "set_parameter", "item": serves[0], "field": "delay", "on": true, "name": "service" }],
        }))
        .unwrap();
    let hall = app.document().template("Hall").unwrap().clone();
    assert_eq!(hall.parameters.len(), 1);
    assert_eq!(hall.parameters[0].objects.len(), 2);
    let model = call(&mut app, "get_model", json!({ "template": "Hall" })).unwrap();
    let mut items: Vec<String> =
        serde_json::from_value(model["parameters"][0]["items"].clone()).unwrap();
    items.sort();
    let mut expected = serves.clone();
    expected.sort();
    assert_eq!(items, expected);
    assert!(hall.net.objects.iter().any(|o| o.name == "Desk"));
    call(&mut app, "edit_model", json!({
            "operations": [{ "op": "update", "item": "Hall", "values": { "service": { "law": "constant", "value": 8.0 } } }],
        }))
        .unwrap();
    let net = app.document();
    let serves: Vec<_> = net
        .transitions
        .iter()
        .filter(|t| t.name == "Serve")
        .collect();
    assert_eq!(serves.len(), 2);
    assert!(
        serves
            .iter()
            .all(|t| t.delay == petri_core::Delay::Constant { value: 8.0 })
    );
}

#[test]
fn templates_are_made_placed_and_parameterized() {
    let mut app = built();
    let made = call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
    assert_eq!(made["template"], "Server");
    call(&mut app, "edit_model", json!({
            "template": "Server",
            "operations": [{ "op": "set_parameter", "item": "Serve", "field": "delay", "on": true, "name": "service" }],
        }))
        .unwrap();
    let placed = call(
        &mut app,
        "insert_template",
        json!({
            "template": "Server", "x": 500, "y": 300,
            "values": { "service": { "law": "constant", "value": 7.0 } },
        }),
    )
    .unwrap();
    let net = app.document();
    let o = placed["object"].as_str().unwrap()[1..]
        .parse::<usize>()
        .unwrap();
    let serve = diagram::members(&net, ObjectId(index(o)))
        .into_iter()
        .find_map(|n| match n {
            Node::Transition(t) => Some(t),
            Node::Place(_) => None,
        })
        .unwrap();
    assert_eq!(
        net.transitions[serve.0 as usize].delay,
        Delay::Constant { value: 7.0 }
    );
    // Editing the instance's nodes is refused, with the way to do it.
    let e = call(
        &mut app,
        "edit_model",
        json!({
            "operations": [{ "op": "update", "item": format!("t{}", serve.0), "priority": 3 }],
        }),
    )
    .unwrap_err();
    assert!(e.contains("edit the template"), "{e}");
    let list = call(&mut app, "list_templates", json!({})).unwrap();
    assert_eq!(list["templates"][0]["parameters"][0]["name"], "service");
}

/// Editing a template so that its instances grow does not leave them over each other.
#[test]
fn instances_that_grow_make_room() {
    let mut app = built();
    call(
        &mut app,
        "make_template",
        json!({ "object": "o1", "name": "Q" }),
    )
    .unwrap();
    let frame = {
        let open = crate::views::in_view(&app.document(), View::Objects);
        crate::diagram::frames(&open)[1].rect
    };
    let below = json!({
        "template": "Q", "x": frame.center().x, "y": frame.max.y + frame.height() / 2.0 + 60.0
    });
    call(&mut app, "insert_template", below).unwrap();
    assert!(crate::views::overlaps(&app.document()).is_empty());
    let read = call(&mut app, "get_model", json!({ "template": "Q" })).unwrap();
    let t = read["transitions"][0]["id"].as_str().unwrap().to_owned();
    let grown = call(
            &mut app,
            "edit_model",
            json!({ "template": "Q", "operations": [
                { "op": "add_place", "key": "$far", "name": "Far", "x": frame.center().x, "y": frame.max.y + 200.0 },
                { "op": "add_arc", "from": t, "to": "$far" }
            ] }),
        )
        .unwrap();
    assert!(grown["moved"].is_array(), "{grown}");
    assert!(crate::views::overlaps(&app.document()).is_empty());
}

#[test]
fn an_input_made_in_the_template_is_linked_in_the_instance() {
    let mut app = built();
    call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
    call(
        &mut app,
        "edit_model",
        json!({
            "template": "Server",
            "operations": [{ "op": "set_input", "place": "Done", "input": true }],
        }),
    )
    .unwrap();
    let model = call(&mut app, "get_model", json!({})).unwrap();
    let done = model["places"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Done")
        .unwrap();
    assert_eq!(done["unconnected_input"], true);
    let done = done["id"].as_str().unwrap().to_owned();
    call(
        &mut app,
        "edit_model",
        json!({
            "operations": [{ "op": "link", "reference": done, "place": "Ready" }],
        }),
    )
    .unwrap();
    let net = app.document();
    let done = diagram::place_id(net.places.iter().position(|p| p.name == "Done").unwrap());
    // Called as in the template, and standing for Ready.
    assert_eq!(net.place_name(done), "Done");
    assert_eq!(net.place_name(net.resolve(done)), "Ready");
}

#[test]
fn templates_are_added_renamed_removed_and_instances_detached() {
    let mut app = built();
    call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
    call(
        &mut app,
        "insert_template",
        json!({ "template": "Server", "name": "Second", "x": 400, "y": 300 }),
    )
    .unwrap();
    let edit = |app: &mut App, op: Value| call(app, "edit_model", json!({ "operations": [op] }));
    let err = edit(&mut app, json!({ "op": "add_template", "name": "Server" })).unwrap_err();
    assert!(err.contains("taken"), "{err}");
    edit(&mut app, json!({ "op": "add_template", "name": "Empty" })).unwrap();
    assert!(app.document().template("Empty").is_some());
    edit(
        &mut app,
        json!({ "op": "rename_template", "template": "Server", "name": "Desk" }),
    )
    .unwrap();
    let of_desk = |app: &App| {
        let net = app.document();
        (net.objects.iter())
            .filter(|o| o.template.as_deref() == Some("Desk"))
            .count()
    };
    assert_eq!(of_desk(&app), 2);
    edit(&mut app, json!({ "op": "detach", "object": "Second" })).unwrap();
    assert_eq!(of_desk(&app), 1);
    let err = edit(&mut app, json!({ "op": "detach", "object": "Second" })).unwrap_err();
    assert!(err.contains("not a template instance"), "{err}");
    let nodes = app.document().transitions.len();
    edit(
        &mut app,
        json!({ "op": "remove_template", "template": "Desk" }),
    )
    .unwrap();
    assert!(app.document().template("Desk").is_none());
    assert_eq!(
        (of_desk(&app), app.document().transitions.len()),
        (0, nodes)
    );
}

#[test]
fn the_library_keeps_and_loses_a_template() {
    let mut app = built();
    app.library.clear();
    call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
    assert!(call(&mut app, "change_library", json!({})).is_err());
    assert!(call(&mut app, "change_library", json!({ "keep": "Nothing" })).is_err());
    let kept = call(&mut app, "change_library", json!({ "keep": "Server" })).unwrap();
    assert_eq!(kept["library"], json!(["Server"]));
    // A script that fails leaves the library as it was too.
    call(
            &mut app,
            "run_script",
            json!({ "script": r#"make_template(#{ object: "Generator", library: true }); throw "no""# }),
        )
        .unwrap_err();
    assert_eq!(app.library.len(), 1);
    let left = call(&mut app, "change_library", json!({ "remove": "Server" })).unwrap();
    assert_eq!(left["library"], json!([]));
    assert!(call(&mut app, "change_library", json!({ "remove": "Server" })).is_err());
}

#[test]
fn a_number_for_a_delay_keeps_its_law() {
    use petri_core::{Delay, ParameterValue};
    let mut app = built();
    call(&mut app, "make_template", json!({ "object": "Generator" })).unwrap();
    call(&mut app, "edit_model", json!({
            "template": "Generator",
            "operations": [{ "op": "set_parameter", "item": "Emit", "field": "delay", "on": true, "name": "t" }],
        }))
        .unwrap();
    call(&mut app, "edit_model", json!({
            "operations": [{ "op": "update", "item": "Generator", "count": 2, "values": { "t": 5 }, "copies": [{}, { "t": 7 }] }],
        }))
        .unwrap();
    let net = app.document();
    let o = net.objects.iter().find(|o| o.name == "Generator").unwrap();
    let exponential = |mean| ParameterValue::Delay(Delay::Exponential { mean });
    assert_eq!(o.values["t"], exponential(5.0));
    assert_eq!(o.copies[1]["t"], exponential(7.0));
}
