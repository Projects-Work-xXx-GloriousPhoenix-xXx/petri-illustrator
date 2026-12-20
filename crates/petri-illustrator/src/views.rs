//! The three drawings of one net (see [`View`]): the Petri net, the objects with their contents,
//! the objects folded into boxes. Each has its own layout; the nodes' `position` is the layout of
//! the view shown, the others wait in their `layouts`. In the folded view an object's nodes keep
//! their shape from the view of the objects, moved together by the object's `folded_offset`.

use std::collections::HashMap;

use eframe::egui::{Pos2, Vec2};
use petri_core::{Layouts, Net, ObjectId, View};

use crate::diagram::{self, Node};

fn layouts(net: &Net, n: Node) -> Layouts {
    match n {
        Node::Place(id) => net.places[id.0 as usize].layouts,
        Node::Transition(id) => net.transitions[id.0 as usize].layouts,
    }
}

fn layouts_mut(net: &mut Net, n: Node) -> &mut Layouts {
    match n {
        Node::Place(id) => &mut net.places[id.0 as usize].layouts,
        Node::Transition(id) => &mut net.transitions[id.0 as usize].layouts,
    }
}

fn pos(at: [f32; 2]) -> Pos2 {
    Pos2::new(at[0], at[1])
}

/// The object at the top level that `n` lies in, if any.
fn top(net: &Net, n: Node) -> Option<ObjectId> {
    let o = n.object(net)?;
    Some(net.ancestors(o).last().copied().unwrap_or(o))
}

fn offset(net: &Net, o: ObjectId) -> Vec2 {
    net.objects[o.0 as usize]
        .folded_offset
        .map_or(Vec2::ZERO, |d| Vec2::new(d[0], d[1]))
}

/// Where `n` is in the view of the objects (its position there, or where it is now).
fn in_objects(net: &Net, n: Node) -> Pos2 {
    layouts(net, n).objects.map_or_else(|| n.position(net), pos)
}

/// Shows `view`: the nodes move to its layout, and the layout shown so far is kept. The folded
/// view folds every object, the view of the objects opens them all.
pub(crate) fn show(net: &mut Net, view: View) {
    if net.view == view {
        return;
    }
    store(net);
    load(net, view);
}

/// A copy of `net` showing `view`.
pub(crate) fn in_view(net: &Net, view: View) -> Net {
    let mut copy = net.clone();
    show(&mut copy, view);
    copy
}

/// Keeps the layout shown in the nodes' `layouts`.
fn store(net: &mut Net) {
    let view = net.view;
    let all: Vec<Node> = diagram::nodes(net).collect();
    if view != View::Folded {
        for n in all {
            let at = n.position(net);
            layouts_mut(net, n).set(view, Some([at.x, at.y]));
        }
        return;
    }
    // Folded: what each object did as a whole goes into its offset; a node moved apart from the
    // rest of its object moves in the view of the objects too.
    let mut by_object: HashMap<ObjectId, Vec<Node>> = HashMap::new();
    for n in all {
        match top(net, n) {
            Some(o) => by_object.entry(o).or_default().push(n),
            None => {
                let at = n.position(net);
                layouts_mut(net, n).folded = Some([at.x, at.y]);
            }
        }
    }
    let close = |a: Vec2, b: Vec2| (a - b).length() < 0.01;
    for (o, nodes) in by_object {
        let before = offset(net, o);
        let deltas: Vec<Vec2> = nodes
            .iter()
            .map(|&n| n.position(net) - (in_objects(net, n) + before))
            .collect();
        let count = |d: Vec2| deltas.iter().filter(|&&e| close(d, e)).count();
        let mut whole = Vec2::ZERO;
        for &d in &deltas {
            if count(d) > count(whole) {
                whole = d;
            }
        }
        let shift = before + whole;
        net.objects[o.0 as usize].folded_offset =
            (shift != Vec2::ZERO).then_some([shift.x, shift.y]);
        for (&n, &d) in nodes.iter().zip(&deltas) {
            if !close(d, whole) || layouts(net, n).objects.is_none() {
                let at = n.position(net) - shift;
                layouts_mut(net, n).objects = Some([at.x, at.y]);
            }
        }
    }
}

/// Moves the nodes to the layout of `view`, which a node lacking a place there takes from the
/// view of the objects, or keeps where it is.
fn load(net: &mut Net, view: View) {
    let all: Vec<Node> = diagram::nodes(net).collect();
    for &n in &all {
        let l = layouts(net, n);
        let at = match view {
            View::Objects => l.objects.map(pos),
            View::Net => l.net.or(l.objects).map(pos),
            View::Folded => match top(net, n) {
                Some(o) => Some(in_objects(net, n) + offset(net, o)),
                None => l.folded.or(l.objects).map(pos),
            },
        };
        if let Some(at) = at {
            n.set_position(net, at);
        }
    }
    let folded = view == View::Folded;
    for object in &mut net.objects {
        object.collapsed = folded;
    }
    net.view = view;
    follow_references(net);
}

/// In the view of the net, a reference place lies under the place it stands for: it is not
/// drawn, and its arcs reach that place.
pub(crate) fn follow_references(net: &mut Net) {
    if net.view != View::Net {
        return;
    }
    for i in 0..net.places.len() {
        if net.places[i].reference.is_some() {
            let target = net.resolve(petri_core::PlaceId(u32::try_from(i).unwrap_or(u32::MAX)));
            net.places[i].position = net.places[target.0 as usize].position;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{add_place, add_reference, add_transition, connect, make_object};

    /// Two objects: a source and a server sharing the queue through a reference place.
    fn model() -> (Net, Node, Node, Node, ObjectId) {
        let mut net = Net::new("views");
        let queue = add_place(&mut net, Pos2::new(0.0, 0.0));
        let emit = add_transition(&mut net, Pos2::new(-100.0, 0.0));
        make_object(&mut net, &[queue, emit]);
        let serve = add_transition(&mut net, Pos2::new(200.0, 0.0));
        let server = make_object(&mut net, &[serve]);
        let Node::Place(q) = queue else {
            unreachable!()
        };
        let input = add_reference(&mut net, q, Some(server));
        connect(&mut net, emit, queue, "standard");
        connect(&mut net, Node::Place(input), serve, "standard");
        (net, queue, serve, Node::Place(input), server)
    }

    #[test]
    fn each_view_keeps_its_own_layout() {
        let (mut net, queue, serve, input, server) = model();
        let objects: Vec<Pos2> = diagram::nodes(&net).map(|n| n.position(&net)).collect();

        show(&mut net, View::Net);
        // The reference lies under its place.
        assert_eq!(input.position(&net), queue.position(&net));
        assert!(!input.visible(&net));
        serve.set_position(&mut net, Pos2::new(100.0, 200.0));

        show(&mut net, View::Folded);
        assert!(net.objects.iter().all(|o| o.collapsed));
        // The server's box moves: its nodes together.
        for n in diagram::nodes_within(&net, server) {
            let at = n.position(&net);
            n.set_position(&mut net, at + Vec2::new(0.0, 300.0));
        }

        show(&mut net, View::Objects);
        let back: Vec<Pos2> = diagram::nodes(&net).map(|n| n.position(&net)).collect();
        assert_eq!(back, objects);
        assert!(net.objects.iter().all(|o| !o.collapsed));

        show(&mut net, View::Net);
        assert_eq!(serve.position(&net), Pos2::new(100.0, 200.0));
        show(&mut net, View::Folded);
        assert_eq!(serve.position(&net), Pos2::new(200.0, 300.0));
        assert_eq!(
            net.objects[server.0 as usize].folded_offset,
            Some([0.0, 300.0])
        );
    }

    #[test]
    fn a_node_moved_apart_in_the_folded_view_moves_in_the_view_of_the_objects() {
        let (mut net, queue, _, _, _) = model();
        show(&mut net, View::Folded);
        queue.set_position(&mut net, Pos2::new(0.0, 60.0));
        show(&mut net, View::Objects);
        assert_eq!(queue.position(&net), Pos2::new(0.0, 60.0));
    }
}
