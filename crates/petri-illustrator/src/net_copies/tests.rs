use petri_core::Direction;

use super::*;
use crate::diagram::Selection;

/// A port ×2 with a packet and a way out, which leads to an output of each copy's own, and a
/// buffer outside that both take from.
fn ports() -> Net {
    let mut net = Net::new("ports");
    let port = net.add_object("Port", 0);
    let packet = net.add_place("Packet", 1);
    let outs = [net.add_place("Out 1", 0), net.add_place("Out 2", 0)];
    let buffer = net.add_place("Buffer", 4);
    let send = net.add_transition("Send", 0);
    let (to_out, to_buffer) = (net.add_place("", 0), net.add_place("", 0));
    for (p, at) in [
        (packet, [0.0, 0.0]),
        (outs[0], [0.0, 300.0]),
        (outs[1], [100.0, 300.0]),
        (buffer, [200.0, 100.0]),
    ] {
        net.places[p.0 as usize].position = at;
    }
    net.transitions[send.0 as usize].position = [0.0, 100.0];
    net.places[to_out.0 as usize].reference = Some(outs[0]);
    net.places[to_out.0 as usize].copy_references = vec![Some(outs[0]), Some(outs[1])];
    net.places[to_buffer.0 as usize].reference = Some(buffer);
    for p in [packet, to_out, to_buffer] {
        net.places[p.0 as usize].object = Some(port);
    }
    net.transitions[send.0 as usize].object = Some(port);
    net.add_input(packet, send, 1, "standard");
    net.add_input(to_buffer, send, 1, "standard");
    net.add_output(send, to_out, 1);
    net.objects[port.0 as usize].count = 2;
    net.views = vec![View::Net, View::Objects];
    net.view = View::Objects;
    net
}

fn place(net: &Net, name: &str) -> usize {
    (net.places.iter())
        .position(|p| p.name == name)
        .unwrap_or_else(|| panic!("no place {name}"))
}

fn in_net_view() -> App {
    let mut app = App::default();
    app.load_new(ports());
    app.show_view(View::Net);
    app
}

#[test]
fn every_copy_leads_to_a_place_of_its_own() {
    let app = in_net_view();
    let net = &app.net;
    let names: Vec<&str> = net.places.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Packet 1", "Packet 2", "Out 1", "Out 2", "Buffer"]);
    assert_eq!(net.transitions.len(), 2);
    assert_eq!(net.arcs.len(), 6);
    let outputs: Vec<(u32, &str)> = (net.arcs.iter())
        .filter(|a| a.direction == Direction::Output)
        .map(|a| {
            let place = &net.places[a.place.0 as usize];
            (a.transition.0, place.name.as_str())
        })
        .collect();
    assert_eq!(outputs, [(0, "Out 1"), (1, "Out 2")]);
    // The first is where the model has it, the other beside all that is there.
    assert_eq!(net.places[0].position, [0.0, 0.0]);
    assert!(net.places[1].position[0] > 200.0);
    assert!(net.validate(&app.registry).is_ok());
}

#[test]
fn looking_changes_nothing() {
    let mut app = App::default();
    app.load_new(ports());
    let before = crate::views::whichever_shown(&app.document());
    app.show_view(View::Net);
    assert!(app.copies_drawn());
    assert_eq!(app.document().places.len(), ports().places.len());
    app.show_view(View::Objects);
    assert!(!app.copies_drawn());
    let after = crate::views::whichever_shown(&app.document());
    assert_eq!(after.places, before.places);
    assert_eq!(after.arcs, before.arcs);
}

/// How the nodes and arcs are drawn, by their names.
fn looks(net: &Net) -> Vec<String> {
    let mut looks: Vec<String> = (net.places.iter())
        .map(|p| format!("{} {:?} {}", p.name, p.position, p.initial_tokens))
        .chain((net.transitions.iter()).map(|t| format!("{} {:?}", t.name, t.position)))
        .chain(net.arcs.iter().map(|a| {
            format!(
                "{} {:?} {} {:?} {:?}",
                net.places[a.place.0 as usize].name,
                a.direction,
                net.transitions[a.transition.0 as usize].name,
                a.color,
                a.bends.get(View::Net)
            )
        }))
        .collect();
    looks.sort();
    looks
}

#[test]
fn the_looks_of_copies_are_kept_in_the_model() {
    let mut app = in_net_view();
    let red = petri_core::Rgb([200, 0, 0]);
    app.net.places[1].position = [-300.0, 40.0];
    app.net.places[1].name = "Packet B".to_owned();
    let i = (app.net.arcs.iter())
        .position(|a| a.transition.0 == 1 && a.direction == Direction::Output)
        .unwrap();
    app.net.arcs[i].color = Some(red);
    app.net.arcs[i].bends.net = Some(vec![[10.0, 20.0]]);
    app.net.arcs[i].bends.ends_mut(View::Net).transition = Some([6.0, 10.0]);
    let lines = [
        LineId::from(&app.net.arcs[i]),
        LineId::from(&app.net.arcs[0]),
    ];
    app.net
        .set_crossing(lines, 0, Some(petri_core::CrossingStyle::Circles));
    let buffer = place(&app.net, "Buffer");
    app.net.places[buffer].initial_tokens = 7;
    let drawn = app.net.clone();
    app.keep_copies();
    assert_eq!(app.net, drawn, "all of it can be done here");
    assert!(app.status.is_none());

    let model = app.document();
    assert_eq!(model.places.len(), ports().places.len());
    assert_eq!(model.places[place(&model, "Buffer")].initial_tokens, 7);
    // Through a file and the other view, and back.
    let text = petri_io::to_pnml(&model);
    let read = petri_io::from_pnml(&text).unwrap().net;
    app.load_new(read);
    app.show_view(View::Objects);
    assert_eq!(app.net.arcs.len(), 3);
    assert!(app.net.arcs.iter().all(|a| a.color.is_none()));
    app.show_view(View::Net);
    // The file may have them in another order.
    assert_eq!(looks(&app.net), looks(&drawn));
    assert_eq!(app.net.crossings.len(), 1);
}

#[test]
fn the_net_itself_is_not_changed_there() {
    let mut app = in_net_view();
    let drawn = app.net.clone();
    app.selection = vec![Selection::Node(Node::Place(place_id(0)))];
    app.net.remove_places(&[place_id(0)]);
    app.keep_copies();
    assert_eq!(app.net, drawn);
    assert!(app.status.take().is_some());
    app.net.places[1].initial_tokens = 5;
    app.keep_copies();
    assert_eq!(app.net, drawn);
    assert!(app.status.is_some());
}

#[test]
fn a_parameter_changed_there_changes_the_model() {
    let mut net = ports();
    net.symbols.push(petri_core::Symbol {
        name: "n".to_owned(),
        value: 4.0,
    });
    net.places[3].tokens_symbol = Some("n".to_owned());
    let mut app = App::default();
    app.load_new(net);
    app.show_view(View::Net);
    app.net.symbols[0].value = 6.0;
    app.net.objects[0].priority = 3;
    app.keep_copies();
    let buffer = place(&app.net, "Buffer");
    assert_eq!(app.net.places[buffer].initial_tokens, 6);
    let model = app.document();
    assert_eq!(model.symbols[0].value, 6.0);
    assert_eq!((model.objects[0].priority, model.objects[0].count), (3, 2));
}

#[test]
fn of_too_many_copies_the_ends_are_drawn() {
    let mut net = ports();
    net.objects[0].count = 200;
    let mut app = App::default();
    app.load_new(net);
    app.show_view(View::Net);
    let names: Vec<&str> = (app.net.transitions.iter())
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(names, ["Send 1", "Send 2", "Send 200"]);
    let packets = (app.net.places.iter()).filter(|p| p.name.starts_with("Packet"));
    assert_eq!(packets.count(), 3);
    assert_eq!(app.copies_from.as_ref().unwrap().gaps.len(), 1);
    // A run has all of them.
    app.set_mode(Mode::Simulate);
    assert!(!app.copies_drawn());
    assert_eq!(app.net.transitions.len(), 1);
}
