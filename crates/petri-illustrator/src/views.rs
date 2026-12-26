//! The three drawings of one net (see [`View`]): the Petri net, the objects with their contents,
//! the objects folded into boxes. Each has its own layout; the nodes' `position` is the layout of
//! the view shown, the others wait in their `layouts`. In the folded view an object's nodes keep
//! their shape from the view of the objects, moved together by the object's `folded_offset`.

use std::collections::HashMap;

use eframe::egui::{Pos2, Rect, Vec2};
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
        }
    }
    match view {
        View::Net => net.arcs.iter_mut().for_each(|a| a.bends.net = None),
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

/// Makes `net`, just read or made, say which views it has, and show the most general one:
/// the folded one, or else that of the objects, or else the net.
pub(crate) fn settle_views(net: &mut Net) {
    let views = net.views_made();
    let wanted = views.last().copied().unwrap_or(net.view);
    let plain = views == [View::Net]
        && diagram::nodes(net).all(|n| layouts(net, n).net.is_none())
        && net.arcs.iter().all(|a| a.bends.net.is_none());
    if plain {
        // Its one layout is that of the net, whatever view an older version showed it in.
        net.view = View::Net;
    } else {
        show(net, wanted);
    }
    net.views = views;
}

/// The nodes in the top-level object `o`.
fn inside(net: &Net, o: ObjectId) -> Vec<Node> {
    diagram::nodes_within(net, o)
}

/// The top-level objects with no place of their own in `view`, one of the views of objects.
fn fresh(net: &Net, view: View) -> Vec<ObjectId> {
    let all = (0..net.objects.len())
        .map(|i| ObjectId(u32::try_from(i).unwrap_or(u32::MAX)))
        .filter(|&o| net.objects[o.0 as usize].parent.is_none());
    match view {
        View::Net => Vec::new(),
        View::Folded => all
            .filter(|&o| net.objects[o.0 as usize].folded_offset.is_none())
            .collect(),
        View::Objects => all
            .filter(|&o| {
                let nodes = inside(net, o);
                !nodes.is_empty() && nodes.iter().all(|&n| layouts(net, n).objects.is_none())
            })
            .collect(),
    }
}

/// The bounds of the nodes of `o`, in the folded view or in the view of the objects.
fn area(net: &Net, o: ObjectId, folded: bool) -> Rect {
    let by = if folded { offset(net, o) } else { Vec2::ZERO };
    let mut area = Rect::NOTHING;
    for n in inside(net, o) {
        area.extend_with(in_objects(net, n) + by);
    }
    area
}

/// The offset a new object `o` gets in the folded view, so that it is beside the same object as
/// in the view of the objects: the nearest one of its template, or the nearest one. `o` has a
/// place in only one of the views yet, the same in both: the folded one if `made_folded`.
fn guess(net: &Net, o: ObjectId, fresh: &[ObjectId], made_folded: bool) -> Vec2 {
    let here = area(net, o, false);
    let template = &net.objects[o.0 as usize].template;
    let known = |x: ObjectId| area(net, x, made_folded);
    let near = (0..net.objects.len())
        .map(|i| ObjectId(u32::try_from(i).unwrap_or(u32::MAX)))
        .filter(|x| {
            let object = &net.objects[x.0 as usize];
            object.parent.is_none()
                && object.folded_offset.is_some()
                && !fresh.contains(x)
                && known(*x).is_finite()
        })
        .min_by(|&a, &b| {
            let far = |x: ObjectId| {
                let other = &net.objects[x.0 as usize].template;
                let alike = template.is_some() && other == template;
                (!alike, (known(x).center() - here.center()).length())
            };
            let (a, b) = (far(a), far(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
    let Some(near) = near else {
        return Vec2::ZERO;
    };
    // On the same side of it, one step away.
    let there = area(net, near, !made_folded);
    let size = if made_folded {
        (there.size() + here.size()) / 2.0 + Vec2::splat(100.0)
    } else {
        diagram::COLLAPSED_SIZE + Vec2::splat(GAP)
    };
    let d = here.center() - known(near).center();
    let step = if d.x.abs() > d.y.abs() {
        Vec2::new(size.x * d.x.signum(), 0.0)
    } else {
        Vec2::new(0.0, size.y * d.y.signum())
    };
    let by = there.center() + step - here.center();
    let by = crate::geometry::snap(by.to_pos2(), diagram::FRAME_GRID).to_vec2();
    if made_folded { -by } else { by }
}

/// Moves object `o` by `by` in the view of the objects only.
fn shift_objects(net: &mut Net, o: ObjectId, by: Vec2) {
    if by == Vec2::ZERO {
        return;
    }
    for n in inside(net, o) {
        let at = in_objects(net, n) + by;
        layouts_mut(net, n).objects = Some([at.x, at.y]);
    }
    let folded = offset(net, o) - by;
    net.objects[o.0 as usize].folded_offset = Some([folded.x, folded.y]);
}

/// Least space between the boxes or frames of objects.
const GAP: f32 = 20.0;

/// Mends a net saved in the folded view: an object that never got a place there and lies over
/// another goes beside its like, and boxes that touch come apart.
pub(crate) fn mend_folded(net: &mut Net) {
    if net.view != View::Folded {
        return;
    }
    let unplaced = fresh(net, View::Folded);
    let frames = diagram::frames(net);
    let covered: Vec<ObjectId> = (unplaced.iter().copied())
        .filter(|&o| {
            (frames.iter().find(|f| f.object == o)).is_some_and(|f| {
                (frames.iter())
                    .any(|g| g.object != o && g.rect.intersects(f.rect.expand(GAP / 2.0)))
            })
        })
        .collect();
    for &o in &covered {
        let by = guess(net, o, &unplaced, false);
        for n in inside(net, o) {
            let at = in_objects(net, n) + by;
            n.set_position(net, at);
        }
    }
    settle(net, &covered);
}

/// Moves objects off the ones they lie over in the view shown: those `fresh` in it, and in the
/// folded view any box over, or touching, one before it. Each goes to the nearest free spot.
pub(crate) fn settle(net: &mut Net, fresh: &[ObjectId]) {
    let folded = net.view == View::Folded;
    let mut frames: Vec<(ObjectId, Rect)> = diagram::frames(net)
        .into_iter()
        .filter(|f| net.objects[f.object.0 as usize].parent.is_none())
        .map(|f| (f.object, f.rect.union(f.title)))
        .collect();
    // Those with a place of their own keep it.
    frames.sort_by_key(|(o, _)| fresh.contains(o));
    let mut taken: Vec<Rect> = diagram::nodes(net)
        .filter(|n| n.object(net).is_none() && n.visible(net))
        .map(|n| n.shape(net).bounds())
        .collect();
    for (o, rect) in frames {
        let clear = |r: Rect| {
            let r = r.expand(GAP - 0.5);
            taken.iter().all(|t| !r.intersects(*t))
        };
        let mut rect = rect;
        if (folded || fresh.contains(&o))
            && !clear(rect)
            && let Some(by) = nearest_clear(|by| clear(rect.translate(by)))
        {
            for n in inside(net, o) {
                let at = n.position(net) + by;
                n.set_position(net, at);
            }
            if !folded {
                // Its box stays where it is in the folded view.
                let at = offset(net, o) - by;
                net.objects[o.0 as usize].folded_offset = Some([at.x, at.y]);
            }
            rect = rect.translate(by);
        }
        taken.push(rect);
    }
}

/// The frames, titles and all, or the boxes of the objects at the top level, and the nodes in no
/// object, in the view shown (the view of the net has only nodes).
pub(crate) fn frames_and_nodes(net: &Net) -> Vec<(Option<ObjectId>, Vec<Node>, Rect)> {
    let frames = (diagram::frames(net).into_iter())
        .filter(|f| net.objects[f.object.0 as usize].parent.is_none())
        .map(|f| {
            let nodes = inside(net, f.object);
            (Some(f.object), nodes, f.rect.union(f.title))
        });
    let nodes = (diagram::nodes(net))
        .filter(|n| n.object(net).is_none())
        .map(|n| (None, vec![n], n.shape(net).bounds()));
    frames.chain(nodes).collect()
}

/// The pairs of objects at the top level whose frames lie over each other in the view of the
/// objects.
pub(crate) fn overlaps(net: &Net) -> Vec<(ObjectId, ObjectId)> {
    let shown = in_view(net, View::Objects);
    let frames: Vec<(ObjectId, Rect)> = (diagram::frames(&shown).iter())
        .filter(|f| shown.objects[f.object.0 as usize].parent.is_none())
        .map(|f| (f.object, f.rect))
        .collect();
    let mut pairs = Vec::new();
    for (i, (a, r)) in frames.iter().enumerate() {
        for (b, s) in &frames[i + 1..] {
            // Frames side by side share an edge.
            if r.shrink(0.5).intersects(s.shrink(0.5)) {
                pairs.push((*a, *b));
            }
        }
    }
    pairs
}

/// Makes room in the view of the objects for frames that grew with their template: those now
/// over, or touching, others they were apart from in `before` push what is below them down, or
/// what is right of them to the right. All that is further that way moves along, so rows and
/// columns stay in line. Frames that lay over each other before stay. Returns the objects moved.
pub(crate) fn make_room(net: &mut Net, before: &Net) -> Vec<ObjectId> {
    let name = |net: &Net, o: Option<ObjectId>| o.map(|o| net.objects[o.0 as usize].name.clone());
    let touch = |a: Rect, b: Rect| a.expand(GAP - 0.5).intersects(b);
    let old = in_view(before, View::Objects);
    let old: Vec<(Option<String>, Rect)> = (frames_and_nodes(&old).into_iter())
        .filter(|(o, ..)| o.is_some())
        .map(|(o, _, rect)| (name(&old, o), rect))
        .collect();
    // How far apart two objects were, to the side and down; nothing for one that was not there.
    let gaps = |a: &Option<String>, b: &Option<String>| {
        let find = |x: &Option<String>| old.iter().find(|(y, _)| x.is_some() && x == y);
        let (r, s) = (find(a)?.1, find(b)?.1);
        Some((r.min - s.max).max(s.min - r.max))
    };

    let shown = net.view;
    let mut open = in_view(net, View::Objects);
    let mut items = frames_and_nodes(&open);
    let start: Vec<Rect> = items.iter().map(|(.., rect)| *rect).collect();
    // The pairs to part, down (1) or to the right (0).
    let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
    for (i, (a, _, r)) in items.iter().enumerate() {
        for (j, (b, _, s)) in items.iter().enumerate().skip(i + 1) {
            if (a.is_none() && b.is_none()) || !touch(*r, *s) {
                continue;
            }
            let axis = match gaps(&name(&open, *a), &name(&open, *b)) {
                Some(gap) if gap.x < GAP - 0.5 && gap.y < GAP - 0.5 => continue,
                // The way they were apart.
                Some(gap) => usize::from(gap.y >= gap.x),
                // The way they are less deep in each other.
                None => {
                    let deep = r.intersect(*s).size();
                    usize::from(deep.y <= deep.x)
                }
            };
            pairs.push((i, j, axis));
        }
    }
    if pairs.is_empty() {
        return Vec::new();
    }
    for axis in [1, 0] {
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by(|&a, &b| start[a].min[axis].total_cmp(&start[b].min[axis]));
        // How far each goes: at least as far as those before it.
        let mut shift = vec![0.0_f32; items.len()];
        let mut far = 0.0_f32;
        for (k, &j) in order.iter().enumerate() {
            for &i in &order[..k] {
                let parted = |p: &(usize, usize, usize)| {
                    p.2 == axis && ((p.0, p.1) == (i, j) || (p.0, p.1) == (j, i))
                };
                if pairs.iter().any(parted) {
                    let need = start[i].max[axis] + shift[i] + GAP - start[j].min[axis];
                    far = far.max((need / diagram::FRAME_GRID).ceil() * diagram::FRAME_GRID);
                }
            }
            shift[j] = far;
        }
        for ((.., rect), d) in items.iter_mut().zip(&shift) {
            rect.min[axis] += d;
            rect.max[axis] += d;
        }
    }

    let mut moved = Vec::new();
    let mut by: HashMap<Node, Vec2> = HashMap::new();
    for ((o, nodes, rect), start) in items.iter().zip(&start) {
        let d = rect.min - start.min;
        if d == Vec2::ZERO {
            continue;
        }
        for &n in nodes {
            let at = n.position(&open) + d;
            n.set_position(&mut open, at);
            by.insert(n, d);
        }
        if let Some(o) = *o {
            // Its box stays where it is in the folded view.
            if let Some(at) = &mut open.objects[o.0 as usize].folded_offset {
                *at = [at[0] - d.x, at[1] - d.y];
            }
            moved.push(o);
        }
    }
    // The bends of a line go with its ends, or go away if these went different ways.
    for (a, b) in diagram::links(&open).collect::<Vec<_>>() {
        let end = |p| by.get(&Node::Place(p)).copied().unwrap_or(Vec2::ZERO);
        let (from, to) = (end(a), end(b));
        let bends = &mut (open.places[a.0 as usize].line)
            .route_mut(View::Objects)
            .bends;
        if from == to {
            for at in bends {
                *at = [at[0] + from.x, at[1] + from.y];
            }
        } else {
            bends.clear();
        }
    }
    show(&mut open, shown);
    *net = open;
    moved
}

/// The shortest step on the grid that is `clear`.
fn nearest_clear(clear: impl Fn(Vec2) -> bool) -> Option<Vec2> {
    const FAR: i16 = 80;
    let step = |k: i16| f32::from(k) * diagram::FRAME_GRID;
    let mut steps: Vec<Vec2> = (-FAR..=FAR)
        .flat_map(|x| (-FAR..=FAR).map(move |y| Vec2::new(step(x), step(y))))
        .collect();
    steps.sort_by(|a, b| a.length_sq().total_cmp(&b.length_sq()));
    steps.into_iter().find(|&by| clear(by))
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

    #[test]
    fn an_object_made_after_folding_goes_beside_its_like_and_boxes_stay_apart() {
        let mut net = Net::new("late");
        let mut objects = Vec::new();
        for k in 0..3_u8 {
            let y = 300.0 * f32::from(k);
            let p = add_place(&mut net, Pos2::new(0.0, y));
            objects.push((make_object(&mut net, &[p]), p));
        }
        show(&mut net, View::Folded);
        // Stacked closer, and away from where they are in the view of the objects.
        for (k, &(_, p)) in (0_u8..).zip(&objects) {
            p.set_position(&mut net, Pos2::new(400.0, 100.0 * f32::from(k)));
        }
        show(&mut net, View::Objects);
        // A new object there: no place of its own in the folded view.
        let late = add_place(&mut net, Pos2::new(0.0, 900.0));
        make_object(&mut net, &[late]);
        let before: Vec<Pos2> = diagram::nodes(&net).map(|n| n.position(&net)).collect();
        show(&mut net, View::Folded);
        for (k, &(_, p)) in (0_u8..).zip(&objects) {
            let at = Pos2::new(400.0, 100.0 * f32::from(k));
            assert_eq!(p.position(&net), at);
        }
        assert!((late.position(&net).x - 400.0).abs() < 100.0);
        let frames = diagram::frames(&net);
        for a in &frames {
            for b in &frames {
                assert!(a == b || !a.rect.expand(GAP / 2.0).intersects(b.rect));
            }
        }
        // And back again: nothing moved.
        show(&mut net, View::Objects);
        let after: Vec<Pos2> = diagram::nodes(&net).map(|n| n.position(&net)).collect();
        assert_eq!(before, after);
    }

    /// Instances in a column, one of another template beside each, that grew down with their
    /// template: they come apart, those beside go down with them, and the boxes stay.
    #[test]
    fn frames_that_grew_make_room_and_rows_stay_in_line() {
        let build = |tall: f32| {
            let mut net = Net::new("grown");
            for k in 0..3_u8 {
                let y = 300.0 * f32::from(k);
                let a = add_place(&mut net, Pos2::new(0.0, y));
                let b = add_place(&mut net, Pos2::new(0.0, y + tall));
                make_object(&mut net, &[a, b]);
                let beside = add_place(&mut net, Pos2::new(300.0, y));
                make_object(&mut net, &[beside]);
            }
            net
        };
        let before = build(60.0);
        for view in [View::Objects, View::Folded, View::Net] {
            let mut net = in_view(&build(400.0), view);
            let boxes = |net: &Net| -> Vec<Rect> {
                let folded = in_view(net, View::Folded);
                diagram::frames(&folded).iter().map(|f| f.rect).collect()
            };
            let folded = boxes(&net);
            assert!(!overlaps(&net).is_empty());
            let moved = make_room(&mut net, &before);
            assert_eq!(moved.len(), 4, "{view:?}: the first row stays");
            assert_eq!(net.view, view);
            assert!(overlaps(&net).is_empty(), "{view:?}");
            if view == View::Folded {
                assert_eq!(boxes(&net), folded);
            }
            let open = in_view(&net, View::Objects);
            for row in open.places.chunks(3) {
                assert_eq!(row[0].position[1], row[2].position[1], "{view:?}");
            }
            let again = net.clone();
            assert!(make_room(&mut net, &before).is_empty());
            assert_eq!(net, again);
        }
        // Frames put over each other by the user stay so.
        let mut net = build(400.0);
        let same = net.clone();
        assert!(make_room(&mut net, &same).is_empty());
        assert_eq!(net, same);
    }

    #[test]
    fn an_object_made_in_the_folded_view_is_not_put_over_others_in_the_objects() {
        let mut net = Net::new("late");
        let a = add_place(&mut net, Pos2::new(0.0, 0.0));
        make_object(&mut net, &[a]);
        let b = add_place(&mut net, Pos2::new(0.0, 300.0));
        make_object(&mut net, &[b]);
        show(&mut net, View::Folded);
        b.set_position(&mut net, Pos2::new(600.0, 0.0));
        let late = add_place(&mut net, Pos2::new(0.0, 300.0));
        make_object(&mut net, &[late]);
        show(&mut net, View::Objects);
        let rects: Vec<Rect> = (diagram::frames(&net).iter())
            .map(|f| f.rect.union(f.title))
            .collect();
        assert!(!rects[1].intersects(rects[2]), "{rects:?}");
        show(&mut net, View::Folded);
        assert_eq!(b.position(&net), Pos2::new(600.0, 0.0));
        assert_eq!(late.position(&net), Pos2::new(0.0, 300.0));
    }

    #[test]
    fn views_are_only_those_added_and_each_keeps_its_layout() {
        let mut net = Net::new("views");
        let p = add_place(&mut net, Pos2::new(0.0, 0.0));
        let t = add_transition(&mut net, Pos2::new(100.0, 0.0));
        connect(&mut net, p, t, "standard");
        connect(&mut net, t, p, "standard");
        net.places[0].label = petri_core::LabelPosition::East;
        // A plain net of an older version, shown as objects: its only view is that of the net.
        settle_views(&mut net);
        assert_eq!(
            (net.view, net.views.as_slice()),
            (View::Net, &[View::Net][..])
        );
        assert!(!remove(&mut net, View::Net), "the last one stays");
        net.places[0].layouts.net_label = Some(petri_core::LabelPosition::West);
        net.arcs[0].bends.net = Some(vec![[-50.0, 40.0]]);

        // The view of the objects starts as the net was, names and bends too.
        add(&mut net, View::Objects);
        assert_eq!(net.views, [View::Net, View::Objects]);
        assert_eq!(p.position(&net), Pos2::new(0.0, 0.0));
        assert_eq!(net.places[0].label, petri_core::LabelPosition::West);
        assert_eq!(net.arcs[0].bends.objects, [[-50.0, 40.0]]);
        p.set_position(&mut net, Pos2::new(0.0, 60.0));
        make_object(&mut net, &[p, t]);
        assert!(!net.has_view(View::Folded), "not made by itself");
        show(&mut net, View::Net);
        assert_eq!(p.position(&net), Pos2::new(0.0, 0.0));

        add(&mut net, View::Folded);
        assert_eq!(net.views, View::ALL);
        assert!(
            !remove(&mut net, View::Objects),
            "objects are never without theirs"
        );
        assert!(remove(&mut net, View::Folded));
        assert_eq!(net.view, View::Objects);
        assert!(net.objects[0].folded_offset.is_none());
        assert!(remove(&mut net, View::Net));
        assert_eq!(net.views, [View::Objects]);
        assert!(net.places[0].layouts.net.is_none());
        // Read again, a file says the same.
        let again = net.clone();
        settle_views(&mut net);
        assert_eq!(net, again);
    }

    #[test]
    fn a_net_opens_in_its_most_general_view() {
        for (views, shown) in [
            (vec![View::Net, View::Objects], View::Objects),
            (vec![View::Objects, View::Folded], View::Folded),
            (View::ALL.to_vec(), View::Folded),
            (vec![View::Objects], View::Objects),
        ] {
            for left in views.clone() {
                let (mut net, ..) = model();
                net.views.clone_from(&views);
                show(&mut net, left);
                settle_views(&mut net);
                assert_eq!(net.view, shown, "{views:?} left in {left:?}");
            }
        }
        let mut plain = Net::new("plain");
        add_place(&mut plain, Pos2::ZERO);
        settle_views(&mut plain);
        assert_eq!(plain.view, View::Net);
    }

    #[test]
    fn only_looking_at_the_views_is_no_change() {
        let (mut net, queue, serve, _, _) = model();
        // A node in no object has a place of its own in each view.
        add_place(&mut net, Pos2::new(0.0, 300.0));
        net.views = View::ALL.to_vec();
        let mut app = crate::app::App::default();
        app.load_new(net);
        assert!(!app.unsaved());
        for view in [View::Net, View::Objects, View::Folded, View::Net] {
            app.show_view(view);
            assert!(!app.unsaved(), "{view:?}");
        }
        for (view, node) in [
            (View::Net, queue),
            (View::Objects, serve),
            (View::Folded, Node::Place(petri_core::PlaceId(2))),
        ] {
            app.show_view(view);
            let at = node.position(&app.net);
            node.set_position(&mut app.net, at + Vec2::new(0.0, 40.0));
            assert!(app.unsaved(), "{view:?}");
            app.show_view(View::Objects);
            assert!(app.unsaved(), "seen from another view too");
            app.show_view(view);
            node.set_position(&mut app.net, at);
            assert!(!app.unsaved(), "{view:?} put back");
        }
        app.net.places[0].initial_tokens += 1;
        assert!(app.unsaved());
    }
}
