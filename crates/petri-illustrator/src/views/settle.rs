//! Objects given room of their own in a view.

use super::{in_objects, in_view, layouts, layouts_mut, offset, show};
use crate::diagram;
use crate::diagram::Node;
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId, View};
use std::collections::HashMap;

/// Makes `net`, just read or made, say which views it has, and show the most general one:
/// the folded one, or else that of the objects, or else the net.
pub(crate) fn settle_views(net: &mut Net) {
    let views = net.views_made();
    let wanted = views.last().copied().unwrap_or(net.view);
    let plain = views == [View::Net]
        && diagram::nodes(net).all(|n| layouts(net, n).net.is_none())
        && net
            .arcs
            .iter()
            .all(|a| a.bends.net.is_none() && a.bends.net_ends.is_none());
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
pub(super) fn fresh(net: &Net, view: View) -> Vec<ObjectId> {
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
pub(super) fn guess(net: &Net, o: ObjectId, fresh: &[ObjectId], made_folded: bool) -> Vec2 {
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
pub(super) fn shift_objects(net: &mut Net, o: ObjectId, by: Vec2) {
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

/// Where the box of an object is in the folded view, by the layouts kept: the middle of its nodes,
/// and the middle of the box, on the grid.
type Middles = (Pos2, Pos2);

/// The boxes, in the folded view, of the objects that have a place of their own there.
pub(super) fn boxes(net: &Net) -> HashMap<ObjectId, Middles> {
    let placed = |o: ObjectId| {
        let object = &net.objects[o.0 as usize];
        object.parent.is_none() && object.folded_offset.is_some()
    };
    if !net.objects.iter().any(|o| o.folded_offset.is_some()) {
        return HashMap::new();
    }
    // Only the nodes known in the view of the objects tell where a box was.
    let known = |n: Node| layouts(net, n).objects.is_some();
    let mut folded = net.clone();
    super::load(&mut folded, View::Folded);
    (diagram::frames(&folded).into_iter())
        .filter(|f| placed(f.object))
        .filter_map(|f| {
            let nodes = inside(net, f.object);
            nodes.iter().any(|&n| known(n)).then(|| {
                let mut area = Rect::NOTHING;
                for n in nodes.into_iter().filter(|&n| known(n)) {
                    area = area.union(n.shape(&folded).bounds());
                }
                (f.object, (area.center(), f.rect.center()))
            })
        })
        .collect()
}

/// Puts the boxes back where they were `before` the nodes moved in the view of the objects: each
/// view keeps its own layout.
pub(super) fn keep_boxes(net: &mut Net, before: &HashMap<ObjectId, Middles>) {
    if before.is_empty() {
        return;
    }
    // The nodes first, exactly; then a box around others inside it, which lie on the grid.
    for on_grid in [false, true] {
        for (o, now) in boxes(net) {
            let Some(was) = before.get(&o) else {
                continue;
            };
            let by = if on_grid {
                was.1 - now.1
            } else {
                was.0 - now.0
            };
            if by.length() > 0.01 {
                let at = offset(net, o) + by;
                net.objects[o.0 as usize].folded_offset = Some([at.x, at.y]);
            }
        }
    }
}

/// Least space between the boxes or frames of objects.
pub(super) const GAP: f32 = 20.0;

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
        moved.extend(*o);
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
