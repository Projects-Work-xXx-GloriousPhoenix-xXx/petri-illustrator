//! The three drawings of one net (see [`View`]): the Petri net, the objects with their contents,
//! the objects folded into boxes. Each has its own layout; the nodes' `position` is the layout of
//! the view shown, the others wait in their `layouts`. In the folded view an object's nodes keep
//! their shape from the view of the objects, moved together by the object's `folded_offset`.

mod settle;

#[cfg(test)]
mod tests;

use crate::diagram;
use crate::diagram::Node;
use eframe::egui::{Pos2, Vec2};
use petri_core::{Layouts, Net, ObjectId, View};
use settle::{boxes, fresh, guess, keep_boxes, shift_objects};
use std::collections::HashMap;

pub(crate) use settle::{frames_and_nodes, make_room, mend_folded, overlaps, settle, settle_views};

fn layouts(net: &Net, n: Node) -> &Layouts {
    match n {
        Node::Place(id) => &net.places[id.0 as usize].layouts,
        Node::Transition(id) => &net.transitions[id.0 as usize].layouts,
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
    // Objects made in another view have no place of their own in this one yet.
    let origin = net.view;
    let fresh = if origin == View::Folded {
        fresh(net, View::Objects)
    } else {
        fresh(net, view)
    };
    store(net);
    if origin == View::Folded {
        // Made in the folded view: beside their like in the view of the objects.
        for &o in &fresh {
            let by = guess(net, o, &fresh, true);
            shift_objects(net, o, -by);
        }
    } else if view == View::Folded {
        for &o in &fresh {
            let by = guess(net, o, &fresh, false);
            net.objects[o.0 as usize].folded_offset = (by != Vec2::ZERO).then_some([by.x, by.y]);
        }
    }
    load(net, view);
    if view != View::Net {
        settle(net, &fresh);
    }
}

/// Makes `view` one of the views `net` has and shows it. It starts from what is shown now; after
/// that each keeps its own layout.
pub(crate) fn add(net: &mut Net, view: View) {
    let mut views = net.views_made();
    if !views.contains(&view) {
        if view == View::Objects {
            // A net only so far: its bends and the places of its names go along.
            for arc in &mut net.arcs {
                if arc.bends.objects.is_empty()
                    && let Some(bends) = &arc.bends.net
                {
                    arc.bends.objects.clone_from(bends);
                }
                if arc.bends.objects_ends.is_empty()
                    && let Some(ends) = arc.bends.net_ends
                {
                    arc.bends.objects_ends = ends;
                }
            }
            for p in &mut net.places {
                p.label = p.layouts.net_label.take().unwrap_or(p.label);
            }
            for t in &mut net.transitions {
                t.label = t.layouts.net_label.take().unwrap_or(t.label);
            }
        }
        views.push(view);
        let shown = net.view;
        for t in &mut net.transitions {
            let turn = t.turn(shown);
            t.set_turn(view, &views, turn);
        }
    }
    net.views = in_order(&views);
    show(net, view);
}

/// Takes `view` out of the views `net` has, with its layout. Whether it could: a net has at least
/// one view, and one with objects has theirs.
pub(crate) fn remove(net: &mut Net, view: View) -> bool {
    if !removable(net, view) {
        return false;
    }
    let mut views = net.views_made();
    views.retain(|&v| v != view);
    if net.view == view {
        let next = if views.contains(&View::Objects) {
            View::Objects
        } else {
            views[0]
        };
        show(net, next);
    }
    for t in &mut net.transitions {
        // Without the view taken out, which goes as one that is left.
        let turn = t.turn(views[0]);
        t.set_turn(views[0], &views, turn);
    }
    net.views = views;
    let all: Vec<Node> = diagram::nodes(net).collect();
    for n in all {
        let layouts = layouts_mut(net, n);
        layouts.set(view, None);
        if view == View::Net {
            layouts.net_label = None;
            layouts.copies.clear();
        }
    }
    match view {
        View::Net => {
            for arc in &mut net.arcs {
                arc.bends.net = None;
                arc.bends.net_ends = None;
                arc.bends.copies.clear();
            }
            net.crossings.retain(|c| c.view != View::Net);
        }
        View::Folded => {
            for o in &mut net.objects {
                o.folded_offset = None;
                o.folded_size = None;
            }
            for p in &mut net.places {
                p.line.folded = petri_core::Route::default();
            }
        }
        View::Objects => {}
    }
    true
}

/// Whether [`remove`] can take `view` out.
pub(crate) fn removable(net: &Net, view: View) -> bool {
    let views = net.views_made();
    views.contains(&view)
        && views.len() > 1
        // The boxes are those of objects: they go first.
        && (view != View::Objects || !(net.is_object_model() || views.contains(&View::Folded)))
}

/// Whether `net` says it is only a Petri net and yet has objects, templates or references.
pub(crate) fn objects_unasked(net: &Net) -> bool {
    !net.views.is_empty() && !net.views.contains(&View::Objects) && net.is_object_model()
}

fn in_order(views: &[View]) -> Vec<View> {
    (View::ALL.into_iter())
        .filter(|v| views.contains(v))
        .collect()
}

/// A copy of `net` showing `view`.
pub(crate) fn in_view(net: &Net, view: View) -> Net {
    let mut copy = net.clone();
    show(&mut copy, view);
    copy
}

/// `net` with all its layouts kept and its most general view shown: the same whichever view `net`
/// shows, so two of them tell whether anything but the view shown differs.
pub(crate) fn whichever_shown(net: &Net) -> Net {
    let mut copy = net.clone();
    // What is shown may have moved since it was kept.
    follow_references(&mut copy);
    store(&mut copy);
    for view in net.views_made() {
        show(&mut copy, view);
    }
    store(&mut copy);
    copy
}

/// Keeps the layout shown in the nodes' `layouts`.
fn store(net: &mut Net) {
    let view = net.view;
    let all: Vec<Node> = diagram::nodes(net).collect();
    if view != View::Folded {
        let before = if view == View::Objects {
            boxes(net)
        } else {
            HashMap::new()
        };
        for n in all {
            let at = n.position(net);
            layouts_mut(net, n).set(view, Some([at.x, at.y]));
        }
        keep_boxes(net, &before);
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
        // Zero too: it has a place in the folded view now.
        net.objects[o.0 as usize].folded_offset = Some([shift.x, shift.y]);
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
/// drawn, and its arcs reach that place. One that stands for a place of the next copy is drawn.
pub(crate) fn follow_references(net: &mut Net) {
    if net.view != View::Net {
        return;
    }
    for i in 0..net.places.len() {
        if net.places[i].reference.is_some() {
            let id = petri_core::PlaceId(u32::try_from(i).unwrap_or(u32::MAX));
            let target = net.resolve(id);
            let at = pos(net.places[target.0 as usize].position);
            // The place of the next copy lies as far as in the view of the objects.
            let off = if net.next_copy_of(id).is_some() {
                let there = |p: petri_core::PlaceId| {
                    let place = &net.places[p.0 as usize];
                    place.layouts.objects.map(pos)
                };
                (there(id).zip(there(target))).map_or(Vec2::new(200.0, 0.0), |(a, b)| a - b)
            } else {
                Vec2::ZERO
            };
            net.places[i].position = (at + off).into();
        }
    }
}

/// Gives place `p`, which was a reference until now, a spot of its own in the view of the net:
/// it lay under its place there.
pub(crate) fn part(net: &mut Net, p: petri_core::PlaceId) {
    const STEP: f32 = 100.0;
    let at = |net: &Net, n: diagram::Node| -> Option<[f32; 2]> {
        if net.view == View::Net {
            return Some(n.position(net).into());
        }
        match n {
            diagram::Node::Place(p) => net.places[p.0 as usize].layouts.get(View::Net),
            diagram::Node::Transition(t) => net.transitions[t.0 as usize].layouts.get(View::Net),
        }
    };
    let Some([x, mut y]) = at(net, diagram::Node::Place(p)) else {
        return;
    };
    let taken: Vec<[f32; 2]> = diagram::nodes(net)
        .filter(|&n| n != diagram::Node::Place(p))
        .filter_map(|n| at(net, n))
        .collect();
    while (taken.iter()).any(|&[a, b]| (a - x).abs() < STEP * 0.6 && (b - y).abs() < STEP * 0.6) {
        y += STEP;
    }
    if net.view == View::Net {
        net.places[p.0 as usize].position = [x, y];
    } else {
        net.places[p.0 as usize]
            .layouts
            .set(View::Net, Some([x, y]));
    }
}
