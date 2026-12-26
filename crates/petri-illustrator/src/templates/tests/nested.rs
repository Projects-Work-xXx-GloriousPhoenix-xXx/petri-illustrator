//! Templates made of objects.

use super::super::derive::derive_all;
use super::super::make::from_object;
use super::super::parameters::{set_parameter, template_value};
use super::super::{
    connect_inputs, depends_on, in_instance, inner_templates, inside_instance, instance_root, kin,
    place_instance,
};
use crate::diagram;
use crate::diagram::{Node, add_place, add_reference, add_transition, connect, make_object};
use eframe::egui::Pos2;
use petri_core::{ArcKindRegistry, Delay, Net, ObjectId, ParameterTarget, ParameterValue, PlaceId};

/// A hall: a queue and two cashiers taking from it, both instances of a template `Cashier`.
/// Returns the net, the hall and the Cashier template's index.
fn hall() -> (Net, ObjectId, usize) {
    let mut net = Net::new("bank");
    let queue = add_place(&mut net, Pos2::new(0.0, 0.0));
    let Node::Place(q) = queue else {
        unreachable!()
    };
    let serve = add_transition(&mut net, Pos2::new(200.0, 0.0));
    let done = add_place(&mut net, Pos2::new(300.0, 0.0));
    let cashier = make_object(&mut net, &[serve, done]);
    let take = add_reference(&mut net, q, Some(cashier));
    connect(&mut net, Node::Place(take), serve, "standard");
    connect(&mut net, serve, done, "standard");
    net.transitions[0].name = "Serve".into();
    net.objects[cashier.0 as usize].name = "Cashier".into();
    let (cashier_template, _) = from_object(&mut net, cashier).unwrap();
    let other = place_instance(&mut net, cashier_template, Pos2::new(250.0, 200.0)).unwrap();
    let input = net.templates[cashier_template].inputs[0];
    connect_inputs(&mut net, other, &[(input, q)]);
    derive_all(&mut net);
    let hall = diagram::group(&mut net, &[cashier, other], &[queue]);
    net.objects[hall.0 as usize].name = "Hall".into();
    (net, hall, cashier_template)
}

#[test]
fn a_template_of_objects_has_instances_with_objects_inside() {
    let (mut net, hall, _) = hall();
    let (t, _) = from_object(&mut net, hall).unwrap();
    let template = &net.templates[t];
    assert_eq!(template.name, "Hall");
    // Its cashiers are instances inside it; the queue is its own, no input.
    assert_eq!(template.net.objects.len(), 2);
    assert!(
        template
            .net
            .objects
            .iter()
            .all(|o| o.template.as_deref() == Some("Cashier"))
    );
    assert!(template.inputs.is_empty());
    assert!(depends_on(&net, "Hall", "Cashier") && !depends_on(&net, "Cashier", "Hall"));
    assert_eq!(inner_templates(&net.templates, "Hall"), ["Cashier"]);
    assert!(inner_templates(&net.templates, "Cashier").is_empty());

    let second = place_instance(&mut net, t, Pos2::new(0.0, 600.0)).unwrap();
    derive_all(&mut net);
    net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    let cashiers = net.children(Some(second));
    assert_eq!(cashiers.len(), 2);
    for &c in &cashiers {
        let o = &net.objects[c.0 as usize];
        assert_eq!(o.template.as_deref(), Some("Cashier"));
        assert!(inside_instance(&net, c));
        // Each takes from the second hall's own queue.
        let reference = diagram::members(&net, c)
            .into_iter()
            .find_map(|n| match n {
                Node::Place(p) if net.places[p.0 as usize].reference.is_some() => Some(p),
                _ => None,
            })
            .unwrap();
        let queue = net.resolve(reference);
        assert_eq!(Node::Place(queue).object(&net), Some(second));
    }
    assert_eq!(diagram::nodes_within(&net, second).len(), 7);
    let serve = net
        .transitions
        .iter()
        .position(|t| t.object == Some(cashiers[0]) && t.name == "Serve")
        .unwrap();
    assert!(in_instance(
        &net,
        Node::Transition(diagram::transition_id(serve))
    ));
    assert_eq!(
        instance_root(&net, cashiers[0]),
        Some(second),
        "a cashier of the hall moves with the hall"
    );
}

#[test]
fn a_change_of_an_inner_template_reaches_every_instance_through_the_outer_one() {
    let (mut net, hall, cashier) = hall();
    let (t, _) = from_object(&mut net, hall).unwrap();
    place_instance(&mut net, t, Pos2::new(0.0, 600.0)).unwrap();
    derive_all(&mut net);
    let serve = net.templates[cashier]
        .net
        .transitions
        .iter()
        .position(|t| t.name == "Serve")
        .unwrap();
    net.templates[cashier].net.transitions[serve].delay = Delay::Constant { value: 5.0 };
    derive_all(&mut net);
    let serves: Vec<_> = net
        .transitions
        .iter()
        .filter(|t| t.name == "Serve")
        .collect();
    assert_eq!(serves.len(), 4);
    assert!(
        serves
            .iter()
            .all(|t| t.delay == Delay::Constant { value: 5.0 })
    );
    // The hall's template follows too.
    assert!(
        net.templates[t]
            .net
            .transitions
            .iter()
            .filter(|t| t.name == "Serve")
            .all(|t| t.delay == Delay::Constant { value: 5.0 })
    );
}

#[test]
fn a_parameter_of_the_whole_sets_the_objects_inside_each_instance() {
    let (mut net, hall, _) = hall();
    let (t, _) = from_object(&mut net, hall).unwrap();
    let second = place_instance(&mut net, t, Pos2::new(0.0, 600.0)).unwrap();
    derive_all(&mut net);
    // The delay of Serve in a cashier of the hall's template, for every cashier.
    let pattern = &net.templates[t].net;
    let serve = pattern
        .transitions
        .iter()
        .position(|t| t.name == "Serve")
        .unwrap();
    let role = pattern.transitions[serve].role.unwrap();
    let cashier = pattern.transitions[serve].object.unwrap();
    let objects = kin(pattern, cashier);
    assert_eq!(objects.len(), 2);
    let target = ParameterTarget::Delay { transition: role };
    set_parameter(&mut net.templates[t], target, &objects[..1], true);
    set_parameter(&mut net.templates[t], target, &objects[1..], true);
    // Both cashiers join one parameter.
    assert_eq!(net.templates[t].parameters.len(), 1);
    let name = net.templates[t].parameters[0].name.clone();
    assert_eq!(name, "Serve delay");
    net.objects[second.0 as usize].values.insert(
        name.clone(),
        ParameterValue::Delay(Delay::Constant { value: 9.0 }),
    );
    derive_all(&mut net);
    let delays = |o: ObjectId| -> Vec<Delay> {
        diagram::nodes_within(&net, o)
            .into_iter()
            .filter_map(|n| match n {
                Node::Transition(t) => Some(net.transitions[t.0 as usize].delay.clone()),
                Node::Place(_) => None,
            })
            .collect()
    };
    assert_eq!(delays(second), vec![Delay::Constant { value: 9.0 }; 2]);
    // The first hall keeps the template's value.
    assert!(
        delays(hall)
            .iter()
            .all(|d| *d != Delay::Constant { value: 9.0 })
    );
    assert_eq!(
        template_value(&net.templates[t], &net.templates[t].parameters[0]),
        Some(ParameterValue::Delay(net.transitions[0].delay.clone()))
    );
    // Turned off in both, it is gone.
    set_parameter(&mut net.templates[t], target, &objects, false);
    assert!(net.templates[t].parameters.is_empty());
}

#[test]
fn an_object_the_template_drops_goes_from_its_instances() {
    let (mut net, hall, _) = hall();
    let (t, _) = from_object(&mut net, hall).unwrap();
    let second = place_instance(&mut net, t, Pos2::new(0.0, 600.0)).unwrap();
    derive_all(&mut net);
    let before = net.objects.len();
    // The template loses its second cashier and the nodes in it.
    let pattern = &mut net.templates[t].net;
    let places: Vec<PlaceId> = (0..pattern.places.len())
        .filter(|&i| pattern.places[i].object == Some(ObjectId(1)))
        .map(diagram::place_id)
        .collect();
    pattern.remove_places(&places);
    while let Some(i) = pattern
        .transitions
        .iter()
        .position(|t| t.object == Some(ObjectId(1)))
    {
        pattern
            .remove_transition(diagram::transition_id(i))
            .unwrap();
    }
    pattern.remove_object(ObjectId(1)).unwrap();
    let removed = derive_all(&mut net);
    assert_eq!(net.objects.len(), before - 2);
    assert_eq!(removed.objects.len(), 2);
    net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    let second = removed.remap_object(second).unwrap();
    assert_eq!(net.children(Some(second)).len(), 1);
    assert_eq!(diagram::nodes_within(&net, second).len(), 4);
}
