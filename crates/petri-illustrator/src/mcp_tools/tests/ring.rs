//! Copies of an object that follow each other in a ring, with probabilities of their own.

use super::call;
use crate::app::{App, Mode};
use crate::copies_ui::columns::{Column, columns, set_differs, set_target, target};
use crate::diagram;
use petri_core::{Net, ObjectId, PlaceId, View};
use serde_json::{Value, json};

fn edit(app: &mut App, op: Value) -> Result<Value, String> {
    call(app, "edit_model", json!({ "operations": [op] }))
}

fn named(net: &Net, name: &str) -> PlaceId {
    let i = net.places.iter().position(|p| p.name == name).unwrap();
    diagram::place_id(i)
}

/// A leg with a start, an end and a ride between them, an instance of a template.
fn leg() -> App {
    let mut app = App::default();
    app.net.view = View::Objects;
    let operations = json!([
        { "op": "add_object", "key": "leg", "name": "Leg" },
        { "op": "add_place", "key": "a", "name": "Start", "tokens": 3, "object": "leg", "x": 0, "y": 0 },
        { "op": "add_place", "key": "b", "name": "End", "object": "leg", "x": 200, "y": 0 },
        { "op": "add_transition", "key": "t", "name": "Ride", "delay": 1.0, "object": "leg", "x": 100, "y": 0 },
        { "op": "add_arc", "from": "a", "to": "t" },
        { "op": "add_arc", "from": "t", "to": "b" }
    ]);
    call(&mut app, "edit_model", json!({ "operations": operations })).unwrap();
    call(&mut app, "make_template", json!({ "object": "o0" })).unwrap();
    app
}

#[test]
fn an_object_becomes_a_ring_of_copies() {
    let mut app = leg();
    let set = json!({ "op": "set_parameter", "item": "t0", "field": "probability", "on": true, "name": "r" });
    let input = json!({ "op": "set_input", "place": "p1", "on": true });
    let args = json!({ "template": "Leg", "operations": [set, input] });
    call(&mut app, "edit_model", args).unwrap();
    let net = app.document();
    let (start, end) = (named(&net, "Start"), named(&net, "End"));
    let (a, b) = (format!("p{}", start.0), format!("p{}", end.0));
    let link = json!({ "op": "link", "reference": b, "place": a, "next_copy": true });
    let why = edit(&mut app, link.clone()).unwrap_err();
    assert!(why.contains("count above 1"), "{why}");

    let copies = json!([{ "r": 0.5 }, { "r": 0.25 }, {}, { "r": 1 }]);
    let count = json!({ "op": "update", "item": "o0", "count": 4, "copies": copies });
    edit(&mut app, count).unwrap();
    edit(&mut app, link).unwrap();
    let wrong = json!({ "op": "update", "item": "o0", "copies": [{ "r": 2 }] });
    assert!(edit(&mut app, wrong).unwrap_err().contains("from 0 to 1"));

    let model = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(
        model["places"][end.0 as usize]["next_copy"], true,
        "{model}"
    );
    let net = app.document();
    net.validate(&app.registry).unwrap();
    assert_eq!(net.next_copy_of(end), Some(ObjectId(0)));
    // It stays so when the instances are made again, and as a copy of the object.
    let mut again = net.clone();
    crate::templates::derive_all(&mut again);
    assert_eq!(again.next_copy_of(named(&again, "End")), Some(ObjectId(0)));
    let twin =
        diagram::duplicate_object(&mut again, ObjectId(0), eframe::egui::vec2(0.0, 400.0)).unwrap();
    let ends = (0..again.places.len()).map(diagram::place_id);
    let of: Vec<_> = ends.filter_map(|p| again.next_copy_of(p)).collect();
    assert_eq!(of, [ObjectId(0), twin]);

    // Written out: four legs, each into the next.
    let full = petri_sim::write_out(&net, 100).unwrap().net;
    let rides: Vec<f64> = full.transitions.iter().map(|t| t.probability).collect();
    // A copy without a value of its own has that of the object.
    assert_eq!(rides, [0.5, 0.25, 0.5, 1.0]);
    let to: Vec<u32> = (full.arcs.iter())
        .filter(|a| a.direction == petri_core::Direction::Output)
        .map(|a| a.place.0)
        .collect();
    assert_eq!(to, [1, 2, 3, 0].map(|k| k + start.0 * 4));

    // The view of the net draws the copies; none is lost on the way there and back.
    app.show_view(View::Net);
    assert_eq!(app.net.transitions.len(), 4);
    app.show_view(View::Objects);
    assert_eq!(app.document().next_copy_of(end), Some(ObjectId(0)));

    let run = json!({ "time": 10 });
    call(&mut app, "simulate_model", run).unwrap();
}

#[test]
fn the_table_leads_a_copy_out_of_the_ring() {
    let mut app = leg();
    let (start, end) = (named(&app.net, "Start"), named(&app.net, "End"));
    app.net.objects[0].count = 3;
    // Drawn by hand: the end is no input yet, and becomes one.
    app.link(end, start);
    assert_eq!(app.net.next_copy_of(end), Some(ObjectId(0)));
    assert_eq!(app.net.templates[0].inputs.len(), 1);
    crate::templates::derive_all(&mut app.net);
    app.net.validate(&app.registry).unwrap();
    let mut net = app.net.clone();
    let end = named(&net, "End");
    assert_eq!(net.next_copy_of(end), Some(ObjectId(0)));

    let away = net.add_place("Away", 0);
    let o = ObjectId(0);
    assert_eq!(columns(&net, o), [Column::Place(end)]);
    set_differs(&mut net, o, &Column::Place(end), true);
    set_target(&mut net, end, 2, away);
    set_target(&mut net, end, 0, away);
    set_target(&mut net, end, 0, start);
    let copies = [0, 1, 2].map(|k| target(&net, end, k));
    assert_eq!(copies, [start, start, away]);
    assert_eq!(
        net.places[end.0 as usize].copy_references,
        [None, None, Some(away)]
    );
    assert_eq!(net.next_copy_of(end), Some(o));

    // Linked outside, it is an ordinary reference again.
    diagram::connect_reference(&mut net, end, away);
    assert_eq!(net.next_copy_of(end), None);

    // Both with tokens: refused.
    let mut two = Net::new("n");
    let o = two.add_object("Leg", 0);
    two.objects[0].count = 2;
    for name in ["A", "B"] {
        let p = two.add_place(name, 1);
        two.places[p.0 as usize].object = Some(o);
    }
    assert!(!diagram::link_next(&mut two, PlaceId(1), PlaceId(0)));
    two.places[0].initial_tokens = 0;
    assert!(diagram::link_next(&mut two, PlaceId(1), PlaceId(0)));
    assert_eq!(two.places[0].initial_tokens, 1);
    assert_eq!(app.mode, Mode::Edit);
}

/// The next copy's tokens are drawn in the end, and the code links it so.
#[test]
fn the_next_copy_is_in_the_run_and_the_code() {
    let mut app = leg();
    let (start, end) = (named(&app.net, "Start"), named(&app.net, "End"));
    app.net.objects[0].count = 2;
    app.link(end, start);
    let code = crate::code::function(&app.net, None);
    assert!(code.contains("next_copy = true"), "{code}");

    // The table of the copies says where each leads.
    use eframe::egui;
    set_differs(&mut app.net, ObjectId(0), &Column::Place(end), true);
    app.selection = vec![diagram::Selection::Object(ObjectId(0))];
    app.copies_open = true;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut seen = 0;
    for _ in 0..3 {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.copies_window(ui.ctx()));
        output.textures_delta.clear();
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        let named = |n: &egui::accesskit::Node| {
            [n.label(), n.value()].contains(&Some("Start of the next copy"))
        };
        seen = nodes.iter().filter(|(_, n)| named(n)).count();
    }
    assert_eq!(seen, 2, "one in each row");

    let mut differed = false;
    app.sim.reset();
    for _ in 0..20 {
        app.sim.step(&app.net, &app.registry).unwrap();
        let p = start;
        let shown = app.sim.marking().unwrap().get(p);
        let next = app.sim.marking_next(&app.net, ObjectId(0)).unwrap().get(p);
        differed |= shown != next;
        assert!(shown <= Some(6) && next <= Some(6));
    }
    assert!(differed);
}

/// A plain object made a ring first keeps it as a template.
#[test]
fn a_ring_can_be_made_a_template() {
    let mut app = leg();
    let detach = json!({ "op": "detach", "object": "o0" });
    edit(&mut app, detach).unwrap();
    let (start, end) = (named(&app.net, "Start"), named(&app.net, "End"));
    app.net.objects[0].count = 5;
    app.link(end, start);
    assert_eq!(app.net.next_copy_of(end), Some(ObjectId(0)));
    call(
        &mut app,
        "make_template",
        json!({ "object": "o0", "name": "Ring" }),
    )
    .unwrap();
    crate::templates::derive_all(&mut app.net);
    app.net.validate(&app.registry).unwrap();
    let end = named(&app.net, "End");
    assert_eq!(app.net.next_copy_of(end), Some(ObjectId(0)));
    let full = petri_sim::write_out(&app.net, 100).unwrap().net;
    let used: std::collections::BTreeSet<PlaceId> = full.arcs.iter().map(|a| a.place).collect();
    assert_eq!(
        used.len(),
        5,
        "each is where one leg ends and another starts"
    );
}
