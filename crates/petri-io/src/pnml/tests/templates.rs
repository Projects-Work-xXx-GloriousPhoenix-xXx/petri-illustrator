//! Templates and objects in files.

use super::super::read::from_pnml;
use super::super::write::to_pnml;
use petri_core::{Delay, LabelPosition, Net, PlaceId};

#[test]
fn round_trip_keeps_objects_and_references() {
    let mut net = Net::new("objects");
    let source = net.add_object("Source & Co", 2);
    let sink = net.add_object("Sink", 0);
    net.objects[sink.0 as usize].collapsed = true;
    let free = net.add_place("Free", 1);
    let queue = net.add_place("Queue", 3);
    net.places[queue.0 as usize].object = Some(source);
    // No name of its own: it is called Queue.
    let reference = net.add_place("", 0);
    net.places[reference.0 as usize].object = Some(sink);
    net.places[reference.0 as usize].reference = Some(queue);
    net.places[reference.0 as usize].label = LabelPosition::South;
    let serve = net.add_transition("Serve", 0);
    net.transitions[serve.0 as usize].object = Some(sink);
    net.add_input(reference, serve, 1, "standard");
    net.add_output(serve, free, 1);

    let text = to_pnml(&net);
    assert!(text.contains("<referencePlace"), "{text}");
    let back = from_pnml(&text).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    // Objects keep their ids; places may come back in another order (page by page), so
    // compare them without their ids.
    assert_eq!(back.net.objects, net.objects);
    let summary = |n: &Net| {
        let mut places: Vec<_> = n
            .places
            .iter()
            .map(|p| {
                (
                    p.name.clone(),
                    p.object,
                    p.reference.map(|r| n.places[r.0 as usize].name.clone()),
                    p.initial_tokens,
                    p.label,
                )
            })
            .collect();
        places.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
        places
    };
    assert_eq!(summary(&back.net), summary(&net));
    let arc = &back.net.arcs[0];
    assert_eq!(back.net.place_name(arc.place), "Queue");
    assert!(back.net.places[arc.place.0 as usize].reference.is_some());
}

#[test]
fn a_reference_keeps_a_name_of_its_own() {
    let mut net = Net::new("names");
    let target = net.add_place("Position 1", 0);
    let object = net.add_object("Generator", 0);
    let income = net.add_place("Income", 0);
    net.places[income.0 as usize].object = Some(object);
    net.places[income.0 as usize].reference = Some(target);
    let same = net.add_place("", 0);
    net.places[same.0 as usize].object = Some(object);
    net.places[same.0 as usize].reference = Some(target);
    let text = to_pnml(&net);
    assert!(text.contains("<text>Income</text>"), "{text}");
    let back = from_pnml(&text).unwrap().net;
    let mut names: Vec<(String, String)> = (0..back.places.len())
        .map(|i| PlaceId(u32::try_from(i).unwrap()))
        .filter(|&p| back.places[p.0 as usize].reference.is_some())
        .map(|p| {
            (
                back.places[p.0 as usize].name.clone(),
                back.place_name(p).to_owned(),
            )
        })
        .collect();
    names.sort();
    // The second is written with the name of its place, and read back without one of its own.
    assert_eq!(
        names,
        [
            (String::new(), "Position 1".to_owned()),
            ("Income".to_owned(), "Income".to_owned())
        ]
    );
}

#[test]
fn templates_and_roles_survive_and_shared_models_become_templates() {
    let mut net = Net::new("bank");
    for name in ["Cashier 1", "Cashier 2"] {
        let o = net.add_object(name, 0);
        net.objects[o.0 as usize].template = Some("Cashier".into());
        let p = net.add_place("Done", 0);
        net.places[p.0 as usize].object = Some(o);
        net.places[p.0 as usize].role = Some(4);
        let t = net.add_transition("Serve", 0);
        net.transitions[t.0 as usize].object = Some(o);
        net.transitions[t.0 as usize].role = Some(7);
        net.add_output(t, p, 1);
    }
    // A turned instance stays turned; the three views keep their layouts.
    net.objects[1].rotation = 72.5;
    net.objects[0].folded_offset = Some([20.0, -40.0]);
    net.objects[0].folded_size = Some([400.0, 80.0]);
    net.objects[0].count = 200;
    net.places[0].layouts.net = Some([100.0, 60.0]);
    net.places[0].layouts.net_label = Some(LabelPosition::SouthWest);
    net.transitions[1].layouts.objects = Some([-20.0, 0.0]);
    net.view = petri_core::View::Folded;
    net.views = vec![petri_core::View::Objects, petri_core::View::Folded];
    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert_eq!(back.net, net);

    // PetriObjModelPaint: two pages from one model, without roles.
    let text = r#"<pnml><net id="n">
            <page id="a"><toolspecific tool="PetriObjModel" version="2.8.1">
              <petriObject name="One" modelId="m1" priority="0"/></toolspecific>
              <place id="a1"/><transition id="a2"/></page>
            <page id="b"><toolspecific tool="PetriObjModel" version="2.8.1">
              <petriObject name="Two" modelId="m1" priority="0"/></toolspecific>
              <place id="b1"/><transition id="b2"/></page>
            <page id="c"><toolspecific tool="PetriObjModel" version="2.8.1">
              <petriObject name="Three" modelId="m2" priority="0"/></toolspecific></page>
            </net></pnml>"#;
    let net = from_pnml(text).unwrap().net;
    let templates: Vec<_> = net.objects.iter().map(|o| o.template.as_deref()).collect();
    assert_eq!(templates, [Some("m1"), Some("m1"), None]);
    assert!(net.places.iter().all(|p| p.role == Some(0)));
    assert!(net.transitions.iter().all(|t| t.role == Some(0)));
}

#[test]
fn templates_and_parameter_values_survive() {
    use petri_core::{Parameter, ParameterTarget, ParameterValue, Template};
    let mut net = Net::new("templates");
    let mut pattern = Net::new("Cashier");
    let t = pattern.add_transition("Serve", 0);
    pattern.transitions[t.0 as usize].role = Some(0);
    net.templates.push(Template {
        name: "Cashier".into(),
        net: pattern,
        inputs: Vec::new(),
        parameters: vec![Parameter {
            name: "Serve delay".into(),
            target: ParameterTarget::Delay { transition: 0 },
            objects: Vec::new(),
        }],
    });
    let o = net.add_object("Cashier 1", 2);
    net.objects[o.0 as usize].template = Some("Cashier".into());
    net.objects[o.0 as usize].values.insert(
        "Serve delay".into(),
        ParameterValue::Delay(Delay::Exponential { mean: 4.0 }),
    );
    let t = net.add_transition("Serve", 0);
    net.transitions[t.0 as usize].object = Some(o);
    net.transitions[t.0 as usize].role = Some(0);
    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net.templates, net.templates);
    assert_eq!(back.net.objects, net.objects);
}

#[test]
fn a_template_of_objects_and_the_objects_in_its_instances_survive() {
    use petri_core::Template;
    let mut net = Net::new("bank");
    // A hall template holding a cashier, an instance of another template.
    let mut pattern = Net::new("Hall");
    let cashier = pattern.add_object("Cashier", 1);
    pattern.objects[cashier.0 as usize].role = Some(0);
    pattern.objects[cashier.0 as usize].template = Some("Cashier".into());
    let serve = pattern.add_transition("Serve", 0);
    pattern.transitions[serve.0 as usize].object = Some(cashier);
    pattern.transitions[serve.0 as usize].role = Some(0);
    net.templates.push(Template {
        name: "Hall".into(),
        net: pattern,
        ..Template::default()
    });
    let hall = net.add_object("Hall 1", 0);
    net.objects[hall.0 as usize].template = Some("Hall".into());
    let inner = net.add_object("Cashier", 1);
    let o = &mut net.objects[inner.0 as usize];
    o.parent = Some(hall);
    o.role = Some(0);
    o.template = Some("Cashier".into());
    let t = net.add_transition("Serve", 0);
    net.transitions[t.0 as usize].object = Some(inner);
    net.transitions[t.0 as usize].role = Some(0);
    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net.templates, net.templates);
    assert_eq!(back.net.objects, net.objects);
    assert_eq!(back.net.transitions, net.transitions);
}

#[test]
fn what_the_copies_have_of_their_own_survives() {
    let mut net = Net::new("copies");
    let [a, b] = ["A", "B"].map(|n| net.add_place(n, 0));
    let o = net.add_object("Port", 0);
    let r = net.add_place("", 0);
    let out = &mut net.places[r.0 as usize];
    (out.object, out.reference) = (Some(o), Some(b));
    out.copy_references = vec![None, Some(a), None, Some(b)];
    net.places[a.0 as usize].shared = true;
    let object = &mut net.objects[o.0 as usize];
    object.count = 4;
    let value = |n| petri_core::ParameterValue::Number(n);
    object.copies = vec![
        [("p".to_owned(), value(1))].into(),
        std::collections::BTreeMap::new(),
        [("p".to_owned(), value(3))].into(),
    ];
    object.copy_symbols = vec![
        std::collections::BTreeMap::new(),
        [("p".to_owned(), "t2".to_owned())].into(),
    ];
    object.template = Some("Port".to_owned());
    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net.objects[0].copies, net.objects[0].copies);
    assert!(back.net.places[0].shared && !back.net.places[1].shared);
    assert_eq!(
        back.net.objects[0].copy_symbols,
        net.objects[0].copy_symbols
    );
    assert_eq!(
        back.net.places[2].copy_references,
        net.places[2].copy_references
    );
}

#[test]
fn copies_in_a_ring_and_probabilities_survive() {
    let mut net = Net::new("ring");
    let o = net.add_object("Leg", 0);
    net.objects[o.0 as usize].count = 3;
    let [start, end] = ["Start", "End"].map(|n| net.add_place(n, 0));
    for p in [start, end] {
        net.places[p.0 as usize].object = Some(o);
    }
    let place = &mut net.places[end.0 as usize];
    (place.reference, place.next_copy) = (Some(start), true);
    net.objects[o.0 as usize].copies = vec![
        std::collections::BTreeMap::new(),
        [(
            "r".to_owned(),
            petri_core::ParameterValue::Probability(0.25),
        )]
        .into(),
    ];
    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net.next_copy_of(end), Some(o));
    assert_eq!(back.net.objects[0].copies, net.objects[0].copies);
}
