//! Tests of [`super`].

use super::*;
use crate::net_copies::drawn;
use crate::repeats;
use crate::repeats::tests::{cashier, shop};
use crate::templates::derive_all;

/// A shop of `n` cashiers, each an instance of one template with a delay and clerks of its own.
fn cashiers(n: usize) -> (Net, Vec<ObjectId>) {
    let mut net = shop(n);
    let found = repeats::find(&net, &cashier(&net, 1)).unwrap();
    let made = repeats::convert(&mut net, &found, &vec![true; n], "Cashier");
    derive_all(&mut net);
    (net, made)
}

/// What a run of `net` has: of each transition its delay and the places around it, with their
/// tokens.
fn runs(net: &Net) -> Vec<String> {
    let run = petri_sim::write_out(net, 1000).unwrap().net;
    let mut all: Vec<String> = (0..run.transitions.len())
        .map(|t| {
            let mut around: Vec<String> = (run.arcs.iter())
                .filter(|a| a.transition.0 as usize == t)
                .map(|a| {
                    let p = &run.places[run.resolve(a.place).0 as usize];
                    let name = p
                        .name
                        .trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
                    format!(
                        "{:?} {name} {} ×{}",
                        a.direction, p.initial_tokens, a.weight
                    )
                })
                .collect();
            around.sort();
            format!("{:?} {around:?}", run.transitions[t].delay)
        })
        .collect();
    all.sort();
    all
}

#[test]
fn instances_become_the_copies_of_one_object() {
    let (mut net, made) = cashiers(3);
    let before = net.clone();
    let one = merge(&mut net, &made).unwrap();
    derive_all(&mut net);
    net.validate(&petri_core::ArcKindRegistry::with_builtins())
        .unwrap();
    assert_eq!(net.objects.len(), 1);
    assert_eq!(net.objects[one.0 as usize].count, 3);
    assert_eq!(net.objects[one.0 as usize].name, "Cashier");
    assert_eq!(runs(&net), runs(&before));
    // And with one that is ×N already.
    let (mut net, made) = cashiers(4);
    let two = merge(&mut net, &made[2..]).unwrap();
    assert_eq!(net.objects[two.0 as usize].count, 2);
    let all = merge(&mut net, &[made[0], made[1], two]).unwrap();
    derive_all(&mut net);
    assert_eq!(net.objects[all.0 as usize].count, 4);
    assert_eq!(runs(&net), runs(&cashiers(4).0));
}

#[test]
fn each_goes_on_to_its_own_place() {
    let (mut net, made) = cashiers(3);
    let done = net.places.iter().position(|p| p.name == "Done").unwrap();
    let other = net.add_place("Other", 0);
    let way = |net: &Net, o: ObjectId| {
        (0..net.places.len())
            .find(|&i| {
                net.places[i].object == Some(o)
                    && net.places[i].reference == Some(diagram::place_id(done))
            })
            .unwrap()
    };
    let second = way(&net, made[1]);
    net.places[second].reference = Some(other);
    let before = net.clone();
    let one = merge(&mut net, &made).unwrap();
    derive_all(&mut net);
    let place = &net.places[way(&net, one)];
    let done = Some(diagram::place_id(done));
    assert_eq!(place.copy_references.len(), 3);
    assert_eq!(place.copy_references[0], done);
    assert_ne!(place.copy_references[1], done);
    assert_eq!(runs(&net), runs(&before));
}

#[test]
fn the_view_of_the_net_stays_as_it_was_drawn() {
    let (mut net, made) = cashiers(3);
    let drawing = |net: &Net| {
        let net = crate::views::in_view(net, View::Net);
        let net = drawn(&net, true).map_or(net, |(net, _)| net);
        let mut at: Vec<String> = diagram::nodes(&net)
            .filter(|n| n.visible(&net))
            .map(|n| format!("{:?} {:?}", n.position(&net), matches!(n, Node::Place(_))))
            .collect();
        at.sort();
        at
    };
    let before = drawing(&net);
    merge(&mut net, &made).unwrap();
    derive_all(&mut net);
    assert_eq!(drawing(&net), before);
}

#[test]
fn what_one_object_cannot_do_is_said() {
    let why = |change: &dyn Fn(&mut Net, &[ObjectId])| {
        let (mut net, made) = cashiers(2);
        change(&mut net, &made);
        let before = net.clone();
        let error = merge(&mut net, &made).unwrap_err();
        assert_eq!(net, before);
        error
    };
    let free = |net: &Net, o: ObjectId| {
        (0..net.places.len())
            .find(|&i| net.places[i].object == Some(o) && net.places[i].reference.is_none())
            .map(diagram::place_id)
            .unwrap()
    };
    let text = why(&|net, made| net.objects[made[1].0 as usize].priority = 5);
    assert!(text.contains("priorities"), "{text}");
    let text = why(&|net, made| {
        let used = free(net, made[1]);
        let outside = net.add_place("Seen", 0);
        net.places[outside.0 as usize].reference = Some(used);
    });
    assert!(text.contains("outside its object"), "{text}");
    let text = why(&|net, made| {
        let place = free(net, made[0]);
        net.places[place.0 as usize].shared = true;
    });
    assert!(text.contains("shared"), "{text}");
    let text = why(&|net, made| {
        let what = petri_core::Quantity::Tokens(free(net, made[1]));
        let test = petri_core::Test::new(what, petri_core::Sign::Equal, 1.0);
        net.stop_when.of = vec![petri_core::Condition::Test(test)];
    });
    assert!(text.contains("condition"), "{text}");
    let text = why(&|net, made| crate::templates::unlink(net, made[1]));
    assert!(text.contains("one template"), "{text}");
}

#[test]
fn the_window_and_the_tools_do_it() {
    use crate::diagram::Selection;
    let (net, made) = cashiers(3);
    let mut app = crate::app::App::default();
    app.load_new(net.clone());
    app.selection = made.iter().map(|&o| Selection::Object(o)).collect();
    app.merge_objects();
    assert_eq!(app.net.objects[0].count, 3);
    assert_eq!(app.selection.len(), 1);
    app.undo();
    assert_eq!(app.net.objects.len(), 3);
    let read = crate::mcp_tools::tests::call(&mut app, "get_model", serde_json::json!({}));
    let args = serde_json::json!({
        "expected_revision": read.unwrap()["revision"],
        "operations": [
            { "op": "merge_objects", "objects": ["o0", "o1", "o2"] },
            { "op": "update", "item": "o0", "name": "Cashiers" },
        ],
    });
    crate::mcp_tools::tests::call(&mut app, "edit_model", args).unwrap();
    assert_eq!(app.net.objects.len(), 1);
    assert_eq!(app.net.objects[0].name, "Cashiers");
    assert_eq!(runs(&app.net), runs(&net));
}
