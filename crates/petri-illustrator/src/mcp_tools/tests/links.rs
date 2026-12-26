//! Links, copies and references by the tools.

use super::super::reading::unconnected_input;
use super::{built, call, rev};
use crate::app::App;
use crate::diagram;
use eframe::egui;
use eframe::egui::Vec2;
use petri_core::{ObjectId, View};
use serde_json::{Value, json};

#[test]
fn a_link_can_be_taken_apart() {
    let mut app = built();
    let model = app.document();
    let r = (0..model.places.len())
        .find(|&i| model.places[i].reference.is_some())
        .unwrap();
    let p = diagram::place_id(r);
    let queue = model.resolve(p);

    // In the window: Delete with the line selected.
    app.net.places[r].layouts.set(View::Net, Some([0.0, 0.0]));
    app.net.places[queue.0 as usize]
        .layouts
        .set(View::Net, Some([0.0, 0.0]));
    app.selection = vec![crate::diagram::Selection::Link(p)];
    app.delete_selection();
    assert_eq!(app.net.places.len(), model.places.len());
    let place = &app.net.places[r];
    assert_eq!((place.reference, place.name.as_str()), (None, "Queue"));
    // It does not hide its former place in the view of the net.
    assert_eq!(place.layouts.get(View::Net), Some([0.0, 100.0]));
    app.net.validate(&app.registry).unwrap();

    // By an assistant, and a second one whose line goes to the first: they stay together.
    let mut app = built();
    let second = diagram::add_reference(&mut app.net, queue, None);
    assert_eq!(app.net.draw_link(second, p), Some(second));
    let args = json!({ "operations": [{ "op": "unlink", "reference": format!("p{r}") }] });
    call(&mut app, "edit_model", args.clone()).unwrap();
    let net = app.document();
    assert_eq!(net.places[r].reference, None);
    assert_eq!(net.places[second.0 as usize].reference, Some(p));
    assert_eq!(net.link_end(second), Some(p));
    assert!(
        call(&mut app, "edit_model", args)
            .unwrap_err()
            .contains("not a reference")
    );

    // An input of an instance is left unconnected; the instance stays as its template.
    let mut app = built();
    call(&mut app, "make_template", json!({ "object": "o0" })).unwrap();
    app.selection = vec![crate::diagram::Selection::Link(p)];
    app.delete_selection();
    let mut net = app.document();
    assert!(unconnected_input(&net, r));
    crate::templates::derive_all(&mut net);
    assert!(unconnected_input(&net, r));
    assert_eq!(net.places.len(), model.places.len());
}

/// Four ports as one: each with its delay and its output.
#[test]
fn copies_may_have_values_and_places_of_their_own() {
    let (net, port, out) = crate::copies_ui::tests::ports();
    let mut app = App::default();
    app.net = net;
    let edit = |app: &mut App, op: Value| call(app, "edit_model", json!({ "operations": [op] }));
    let (port, out) = (format!("o{}", port.0), format!("p{}", out.0));
    let slow = json!({ "op": "set_model_parameter", "name": "slow", "value": 9 });
    edit(&mut app, slow).unwrap();
    let law = json!({ "law": "exponential", "mean": 4 });
    let copies = json!([{ "t": 1 }, { "t": "slow" }, { "t": 3 }, { "t": law }]);
    edit(
        &mut app,
        json!({ "op": "update", "item": port, "copies": copies }),
    )
    .unwrap();
    let places = json!(["p1", "p2", "p3", "p0"]);
    edit(
        &mut app,
        json!({ "op": "link", "reference": out, "places": places }),
    )
    .unwrap();
    let bad = json!({ "op": "update", "item": port, "copies": [{ "speed": 2 }] });
    assert!(edit(&mut app, bad).unwrap_err().contains("no parameter"));
    let many = json!({ "op": "link", "reference": out, "places": ["p0", "p0", "p0", "p0", "p0"] });
    assert!(edit(&mut app, many).unwrap_err().contains("count of 4"));

    let model = call(&mut app, "get_model", json!({})).unwrap();
    let place = &model["places"][out[1..].parse::<usize>().unwrap()];
    assert_eq!(place["copies_to"], places);
    // Each output is used by some copy.
    let warnings = app.tool_validate()["warnings"].to_string();
    assert!(!warnings.contains("has no arcs"), "{warnings}");
    assert_eq!(diagram::shared_places(&app.document()).len(), 4);
    let object = &model["objects"][0];
    assert_eq!(object["copies"][1]["t"]["delay"]["value"], 9.0, "{object}");
    assert_eq!(object["copies_bind"][1]["t"], "slow");
    assert_eq!(object["copies"].as_array().unwrap().len(), 4);

    // The place in the port, one for all of them: set in the template.
    let common = json!({ "op": "update", "item": "p0", "shared": true });
    let args = json!({ "template": "Port", "operations": [common] });
    call(&mut app, "edit_model", args).unwrap();
    let model = call(&mut app, "get_model", json!({})).unwrap();
    let shared: Vec<_> = (model["places"].as_array().unwrap().iter())
        .filter(|p| p["shared"] == true)
        .collect();
    assert_eq!(shared.len(), 1, "{model}");
    assert_eq!(shared[0]["object"], "o0");

    let place = json!({ "op": "link", "reference": out, "places": [] });
    edit(&mut app, place).unwrap();
    edit(
        &mut app,
        json!({ "op": "update", "item": port, "copies": [] }),
    )
    .unwrap();
    assert!(!app.document().copies_differ(ObjectId(0)));
}

/// 200 generators as one object: drawn so, kept by a copy and a file, and run all.
#[test]
fn an_object_may_stand_for_many_equal_ones() {
    let mut app = built();
    let update = |app: &mut App, count: Value| {
        let args = json!({ "operations": [{ "op": "update", "item": "o0", "count": count }] });
        call(app, "edit_model", args)
    };
    assert!(update(&mut app, json!(0)).unwrap_err().contains("from 1"));
    update(&mut app, json!(200)).unwrap();
    let model = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(model["objects"][0]["count"], 200);
    assert_eq!(model["objects"][1]["count"], 1);

    let run = call(&mut app, "simulate_model", json!({ "time": 100 })).unwrap();
    let emit = &run["transitions"][0];
    assert_eq!(
        (&emit["copies"], &emit["busy"]),
        (&json!(200), &json!(200.0))
    );
    // Each emits every 2 on average: 50 times in 100, 10 000 in all.
    let all = emit["firings"].as_f64().unwrap();
    assert!((all / 10_000.0 - 1.0).abs() < 0.05, "{all}");
    let one = &emit["one_copy"]["firings"];
    assert!(one["least"].as_f64() < one["mean"].as_f64());
    let queue = (run["places"].as_array().unwrap().iter())
        .find(|p| p["name"] == "Server.Queue")
        .unwrap();
    assert!(queue["copies"].is_null(), "one queue for all: {queue}");

    let mut net = app.document();
    let copy = diagram::duplicate_object(&mut net, ObjectId(0), Vec2::ZERO).unwrap();
    assert_eq!(net.objects[copy.0 as usize].count, 200);
    assert_eq!(net.objects[0].label(), "Generator ×200");

    // As an object inside a template's: its instances have as many.
    let hall = diagram::group(&mut net, &[ObjectId(0)], &[]);
    let (_, carried) = crate::templates::from_object(&mut net, hall).unwrap();
    assert_eq!(carried.dropped_arcs, 0);
    crate::templates::place_instance(&mut net, 0, egui::Pos2::new(0.0, 900.0)).unwrap();
    crate::templates::derive_all(&mut net);
    let many = net.objects.iter().filter(|o| o.count == 200).count();
    assert_eq!(
        many, 3,
        "the one, its duplicate and the one in the new instance"
    );
}

#[test]
fn a_reference_can_be_called_otherwise_than_its_place() {
    let mut app = built();
    let model = call(&mut app, "get_model", json!({})).unwrap();
    let out = model["places"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["reference_to"].is_string())
        .unwrap()
        .clone();
    // Without a name of its own it is called as its place.
    assert_eq!(out["name"], "Queue");
    let id = out["id"].as_str().unwrap().to_owned();
    let r = rev(&app);
    call(
        &mut app,
        "edit_model",
        json!({
            "expected_revision": r,
            "operations": [
                { "op": "update", "item": id, "name": "Income" },
                { "op": "update", "item": "Queue", "name": "Position 1" },
            ],
        }),
    )
    .unwrap();
    let net = app.document();
    let i = id.trim_start_matches('p').parse::<usize>().unwrap();
    let reference = diagram::place_id(i);
    assert_eq!(net.place_name(reference), "Income");
    assert_eq!(net.place_name(net.resolve(reference)), "Position 1");
    // Statistics name the shared place once, by the place it stands for.
    assert_eq!(net.qualified_place_name(reference), "Server.Position 1");
}

#[test]
fn a_template_input_keeps_the_name_of_its_reference() {
    let mut app = built();
    let r = rev(&app);
    let model = call(&mut app, "get_model", json!({})).unwrap();
    let out = model["places"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["reference_to"].is_string())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let generator = model["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "Generator")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    call(
        &mut app,
        "edit_model",
        json!({
            "expected_revision": r,
            "operations": [{ "op": "update", "item": out, "name": "Out" }],
        }),
    )
    .unwrap();
    call(
        &mut app,
        "make_template",
        json!({ "object": generator, "name": "Source" }),
    )
    .unwrap();
    let template = call(&mut app, "get_model", json!({ "template": "Source" })).unwrap();
    let names: Vec<&str> = template["places"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect();
    assert!(names.contains(&"Out"), "{names:?}");
    // The instance still calls it Out, and it still stands for Queue.
    let net = app.document();
    let i = out.trim_start_matches('p').parse::<usize>().unwrap();
    assert_eq!(net.place_name(diagram::place_id(i)), "Out");
    assert_eq!(net.place_name(net.resolve(diagram::place_id(i))), "Queue");
}
