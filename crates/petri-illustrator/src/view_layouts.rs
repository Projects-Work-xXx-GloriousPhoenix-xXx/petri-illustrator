//! A layout for one view made from that of another, for the user to finish by hand: the folded
//! boxes as the objects lie, only closer; the open objects as the boxes lie, only wider; the
//! Petri net as the objects lie, without the room their frames took.

use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, Route, View};

use crate::diagram::{self, Node};
use crate::views;

/// Least space between boxes or frames laid out here, to the side and down: the lines between
/// them run there.
const GAP: Vec2 = Vec2::new(100.0, 60.0);
/// Least space between what was in different objects, in the view of the net, and between nodes
/// in no object.
const NET_GAP: Vec2 = Vec2::new(60.0, 80.0);
/// How far apart, at least, rows (or columns) are that do not lie over one another.
const STEP: f32 = 40.0;
const GRID: f32 = diagram::FRAME_GRID;

/// The view that `view` can take its layout from.
pub(crate) fn source(view: View) -> View {
    match view {
        View::Net | View::Folded => View::Objects,
        View::Objects => View::Folded,
    }
}

/// Whether `net` has `view`, the view it takes its layout from, and objects.
pub(crate) fn can_take(net: &Net, view: View) -> bool {
    !net.objects.is_empty() && net.has_view(view) && net.has_view(source(view))
}

/// Shows `view` laid out anew from its [`source`]. Lines bent or tied to a spot of a box by hand
/// there are drawn by the program again. The other views stay as they are. Whether it could.
pub(crate) fn take(net: &mut Net, view: View) -> bool {
    if !can_take(net, view) {
        return false;
    }
    let from = views::in_view(net, source(view));
    views::show(net, view);
    let made = net.views_made();
    for t in &mut net.transitions {
        // Where it is drawn in both.
        if view == View::Net || t.object.is_none() {
            let turn = t.turn(from.view);
            t.set_turn(view, &made, turn);
        }
    }
    let apart = |net: &Net, a: &petri_core::Arc| {
        Node::Place(net.resolve(a.place)).position(net)
            - Node::Transition(a.transition).position(net)
    };
    if view == View::Net {
        // Bends are steps from the transition: they hold where the place kept its side of it.
        let before: Vec<Vec2> = (net.arcs.iter())
            .map(|a| Node::Place(a.place).position(&from) - at_transition(&from, a))
            .collect();
        lay_net(net, &from);
        // The copies of objects ×N go beside each other again.
        for p in &mut net.places {
            p.layouts.copies.clear();
        }
        for t in &mut net.transitions {
            t.layouts.copies.clear();
        }
        for arc in &mut net.arcs {
            arc.bends.copies.clear();
        }
        for (i, before) in before.into_iter().enumerate() {
            let kept = (apart(net, &net.arcs[i]) - before).length() < 0.01;
            let bends = &mut net.arcs[i].bends;
            bends.net = (!kept && !bends.objects.is_empty()).then(Vec::new);
        }
        return true;
    }
    for p in &mut net.places {
        *p.line.route_mut(view) = Route::default();
    }
    let before: Vec<Vec2> = net.arcs.iter().map(|a| apart(net, a)).collect();
    let places: Vec<Rect> = (views::frames_and_nodes(&from).into_iter())
        .map(|(.., rect)| rect)
        .collect();
    // A box has room for its ports, and these change sides as the boxes move.
    for _ in 0..3 {
        lay_objects(net, &places);
    }
    for (i, before) in before.into_iter().enumerate() {
        // Only an arc between nodes in no object can have changed.
        let arc = &net.arcs[i];
        let loose = net.transitions[arc.transition.0 as usize].object.is_none();
        if loose && (apart(net, arc) - before).length() > 0.01 {
            net.arcs[i].bends.objects.clear();
        }
    }
    true
}

fn at_transition(net: &Net, a: &petri_core::Arc) -> Pos2 {
    Node::Transition(a.transition).position(net)
}

/// Moves the objects (whole) and the nodes in none, in the view shown, to lie as `places` do.
fn lay_objects(net: &mut Net, places: &[Rect]) {
    let items = views::frames_and_nodes(net);
    if items.len() != places.len() {
        return;
    }
    let loose: Vec<bool> = items.iter().map(|(o, ..)| o.is_none()).collect();
    let sizes: Vec<Vec2> = items.iter().map(|(.., rect)| rect.size()).collect();
    let [x, y] = [0, 1].map(|axis| {
        let mut at = spread(places, &sizes, &loose, axis);
        if net.view == View::Folded {
            // Boxes round to the grid away from zero: left of it and above it they would not
            // keep in line with the others.
            let least = (at.iter().zip(&sizes))
                .map(|(x, size)| x - size[axis] / 2.0)
                .fold(f32::INFINITY, f32::min);
            if least < GRID {
                let by = ((GRID - least) / GRID).ceil() * GRID;
                at.iter_mut().for_each(|x| *x += by);
            }
        }
        at
    });
    for (i, (object, nodes, rect)) in items.into_iter().enumerate() {
        let by = Pos2::new(x[i], y[i]) - rect.center();
        // Halves all go one way: what is in line stays so.
        let by = (by / GRID + Vec2::splat(0.5)).floor() * GRID;
        for n in nodes {
            let at = n.position(net) + by;
            n.set_position(net, at);
        }
        if net.view == View::Objects
            && let Some(o) = object
            && let Some(at) = &mut net.objects[o.0 as usize].folded_offset
        {
            // Its box stays where it is in the folded view.
            *at = [at[0] - by.x, at[1] - by.y];
        }
    }
}

/// The way two things are apart: to the side (0) or down (1).
fn way(a: Rect, b: Rect) -> usize {
    let gap = (a.min - b.max).max(b.min - a.max);
    usize::from(gap.y >= gap.x)
}

/// New middles, along `axis`, of objects and `loose` nodes of these `sizes` that lay at `places`: in the same order,
/// those about in line exactly so, those that were apart that way at least a gap apart, and
/// otherwise as close as that lets them.
fn spread(places: &[Rect], sizes: &[Vec2], loose: &[bool], axis: usize) -> Vec<f32> {
    let middle = |i: usize| places[i].center()[axis];
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by(|&a, &b| middle(a).total_cmp(&middle(b)));
    let apart = |i: usize, j: usize| way(places[i], places[j]) == axis;
    // In line: by their middles, or by an edge.
    let in_line = |i: usize, j: usize| {
        let (a, b) = (places[i], places[j]);
        let (p, q) = (a.size()[axis], b.size()[axis]);
        // A node beside an object is in line with it if beside its middle part.
        let least = if loose[i] == loose[j] {
            p.min(q)
        } else {
            p.max(q)
        };
        let off = (middle(i) - middle(j)).abs();
        let edges = (a.min[axis] - b.min[axis])
            .abs()
            .min((a.max[axis] - b.max[axis]).abs());
        off.min(edges) <= (least * 0.25).max(GRID)
    };
    let mut lines: Vec<Vec<usize>> = Vec::new();
    for i in order {
        match lines.last_mut() {
            Some(line) if line.iter().all(|&j| !apart(i, j) && in_line(i, j)) => line.push(i),
            _ => lines.push(vec![i]),
        }
    }
    let count = lines.len();
    if count == 0 {
        return Vec::new();
    }
    let was: Vec<f32> = (lines.iter())
        .map(|line| {
            #[allow(clippy::cast_precision_loss)]
            let n = line.len() as f32;
            line.iter().map(|&i| middle(i)).sum::<f32>() / n
        })
        .collect();
    // How far line `v` must be after line `u`, for every u < v.
    let need = |u: usize, v: usize| {
        let mut least = 0.0_f32;
        for &i in &lines[u] {
            for &j in &lines[v] {
                if apart(i, j) {
                    let gap = if loose[i] && loose[j] { NET_GAP } else { GAP };
                    least = least.max((sizes[i][axis] + sizes[j][axis]) / 2.0 + gap[axis]);
                }
            }
        }
        if v == u + 1 {
            least = least.max(STEP);
        }
        (least / GRID).ceil() * GRID
    };
    let mut needs: Vec<Vec<(usize, f32)>> = vec![Vec::new(); count];
    let mut soonest = vec![0.0_f32; count];
    for v in 0..count {
        for u in 0..v {
            let d = need(u, v);
            if d > 0.0 {
                needs[u].push((v, d));
                soonest[v] = soonest[v].max(soonest[u] + d);
            }
        }
    }
    let end = soonest.last().copied().unwrap_or(0.0);
    let mut latest = vec![end; count];
    for u in (0..count).rev() {
        for &(v, d) in &needs[u] {
            latest[u] = latest[u].min(latest[v] - d);
        }
    }
    // Those with room to spare lie between their neighbours as they did.
    let mut at = soonest;
    for v in 1..count {
        let rest = was[count - 1] - was[v - 1];
        let share = if rest > 0.0 {
            (was[v] - was[v - 1]) / rest
        } else {
            0.0
        };
        let wish = at[v - 1] + share * (end - at[v - 1]);
        let wish = (wish / GRID).round() * GRID;
        at[v] = wish.min(latest[v]).max(at[v]);
        for &(w, d) in &needs[v] {
            at[w] = at[w].max(at[v] + d);
        }
    }
    let start = was.first().map_or(0.0, |x| (x / GRID).round() * GRID);
    let mut middles = vec![0.0; places.len()];
    for (line, x) in lines.iter().zip(at) {
        for &i in line {
            middles[i] = start + x;
        }
    }
    middles
}

/// The middles of boxes of these `sizes` put in columns and rows (these may be fractions): each
/// column as wide as its widest box, boxes in one row in line.
pub(crate) fn in_columns(cells: &[(usize, f32)], sizes: &[Vec2]) -> Vec<Pos2> {
    // Far more to the side than down: only boxes of one column keep apart downwards. Rows a third
    // of a step from each other or nearer are in line.
    let places: Vec<Rect> = (cells.iter())
        .map(|&(column, row)| {
            #[allow(clippy::cast_precision_loss)]
            let at = Pos2::new(column as f32 * 1.0e5, row * 3.0 * GRID);
            Rect::from_center_size(at, Vec2::splat(1.0))
        })
        .collect();
    let loose = vec![false; cells.len()];
    let [x, y] = [0, 1].map(|axis| spread(&places, sizes, &loose, axis));
    x.into_iter().zip(y).map(|(x, y)| Pos2::new(x, y)).collect()
}

/// Lays the nodes out in the view of the net as in `from`, which shows the objects, less the
/// empty strips across the whole drawing that parted them. So each object keeps its shape, and
/// what was in line stays in line.
fn lay_net(net: &mut Net, from: &Net) {
    let mut groups: Vec<(Rect, Vec<Node>)> = Vec::new();
    for (_, nodes, _) in views::frames_and_nodes(from) {
        // A reference place is not drawn there: it lies under its place.
        let drawn: Vec<Node> = nodes.into_iter().filter(|n| n.visible(net)).collect();
        let bounds = (drawn.iter()).fold(Rect::NOTHING, |r, n| r.union(n.shape(from).bounds()));
        if bounds.is_finite() {
            groups.push((bounds, drawn));
        }
    }
    let mut by = vec![Vec2::ZERO; groups.len()];
    for axis in 0..2 {
        let mut order: Vec<usize> = (0..groups.len()).collect();
        order.sort_by(|&a, &b| groups[a].0.min[axis].total_cmp(&groups[b].0.min[axis]));
        let (mut far, mut shift) = (f32::NEG_INFINITY, 0.0);
        for i in order {
            let rect = groups[i].0;
            let spare = rect.min[axis] - far - NET_GAP[axis];
            if spare.is_finite() && spare > 0.0 {
                shift -= (spare / GRID).floor() * GRID;
            }
            by[i][axis] = shift;
            far = far.max(rect.max[axis]);
        }
    }
    for ((_, nodes), by) in groups.iter().zip(by) {
        for &n in nodes {
            n.set_position(net, n.position(from) + by);
        }
    }
    for p in &mut net.places {
        p.layouts.net_label = None;
    }
    for t in &mut net.transitions {
        t.layouts.net_label = None;
    }
    views::follow_references(net);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{add_place, add_reference, add_transition, connect, make_object};
    use petri_core::{ObjectId, PlaceId};

    /// Two rows of three objects (place → transition), far apart and a little out of line, each
    /// taking from the place of the one before it; and a place in no object below.
    fn model() -> (Net, Vec<ObjectId>) {
        let mut net = Net::new("rows");
        let mut objects = Vec::new();
        let mut last: Option<PlaceId> = None;
        for row in 0..2_u8 {
            for column in 0..3_u8 {
                let x = 600.0 * f32::from(column);
                let y = 500.0 * f32::from(row) + 20.0 * f32::from(column % 2);
                let t = add_transition(&mut net, Pos2::new(x, y));
                let p = add_place(&mut net, Pos2::new(x + 100.0, y));
                let o = make_object(&mut net, &[t, p]);
                connect(&mut net, t, p, "standard");
                if let Some(q) = last {
                    let r = Node::Place(add_reference(&mut net, q, Some(o)));
                    r.set_position(&mut net, Pos2::new(x - 100.0, y));
                    connect(&mut net, r, t, "standard");
                }
                let Node::Place(p) = p else { unreachable!() };
                last = Some(p);
                objects.push(o);
            }
        }
        add_place(&mut net, Pos2::new(600.0, 1000.0));
        net.views = View::ALL.to_vec();
        (net, objects)
    }

    fn rects(net: &Net) -> Vec<Rect> {
        (views::frames_and_nodes(net).into_iter())
            .map(|(.., r)| r)
            .collect()
    }

    fn assert_apart(rects: &[Rect]) {
        for (i, a) in rects.iter().enumerate() {
            for b in &rects[i + 1..] {
                assert!(!a.expand(20.0).intersects(*b), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn boxes_lie_as_the_objects_do_in_line_and_closer() {
        let (mut net, _) = model();
        let open = rects(&net);
        net.places[2].line.folded.bends = vec![[0.0, 0.0]];
        assert!(take(&mut net, View::Folded));
        assert_eq!(net.view, View::Folded);
        assert!(net.places.iter().all(|p| p.line.folded.is_empty()));
        let boxes = rects(&net);
        assert_apart(&boxes);
        for row in [0, 3] {
            for i in row..row + 3 {
                assert_eq!(boxes[i].center().y, boxes[row].center().y);
                assert!((boxes[i].center().x - boxes[i % 3].center().x).abs() <= GRID / 2.0);
            }
            let step = boxes[row + 1].min.x - boxes[row].max.x;
            assert!((GAP.x - GRID..=GAP.x + GRID).contains(&step), "{step}");
        }
        assert!(boxes[3].min.y > boxes[0].max.y && boxes[6].min.y > boxes[3].max.y);
        // The objects stay, and once more changes nothing.
        views::show(&mut net, View::Objects);
        assert_eq!(rects(&net), open);
        assert!(take(&mut net, View::Folded));
        assert_eq!(rects(&net), boxes);
    }

    #[test]
    fn objects_open_where_their_boxes_are_and_frames_stay_apart() {
        let (mut net, objects) = model();
        take(&mut net, View::Folded);
        // The first box goes to the end of the second row.
        let far = rects(&net)[5].center() + Vec2::new(300.0, 0.0) - rects(&net)[0].center();
        for n in diagram::nodes_within(&net, objects[0]) {
            let at = n.position(&net) + far;
            n.set_position(&mut net, at);
        }
        let boxes = rects(&net);
        assert!(take(&mut net, View::Objects));
        let frames = rects(&net);
        assert_apart(&frames);
        assert!(frames[0].min.x > frames[5].max.x);
        assert_eq!(frames[0].center().y, frames[5].center().y);
        views::show(&mut net, View::Folded);
        assert_eq!(rects(&net), boxes, "the boxes stay");
    }

    #[test]
    fn the_net_keeps_the_shape_of_the_objects_without_the_room_between() {
        let (mut net, objects) = model();
        let open = net.clone();
        // An arc of the object bent by hand, and one from a reference place.
        net.arcs[0].bends.objects = vec![[50.0, 40.0]];
        net.arcs[2].bends.objects = vec![[-50.0, 40.0]];
        assert!(take(&mut net, View::Net));
        let wide = |net: &Net| {
            (diagram::nodes(net).filter(|n| n.visible(net)))
                .fold(Rect::NOTHING, |r, n| r.union(n.shape(net).bounds()))
        };
        assert!(wide(&net).width() < wide(&open).width() * 0.7);
        assert!(wide(&net).height() < wide(&open).height() * 0.7);
        for &o in &objects {
            let own: Vec<Node> = (diagram::nodes_within(&net, o).into_iter())
                .filter(|n| n.visible(&net))
                .collect();
            assert_eq!(
                own[0].position(&net) - own[1].position(&net),
                own[0].position(&open) - own[1].position(&open)
            );
        }
        assert!(net.arcs[0].bends.net.is_none(), "as in the objects");
        assert_eq!(net.arcs[2].bends.net.as_deref(), Some(&[][..]));
        views::show(&mut net, View::Objects);
        for n in diagram::nodes(&net) {
            assert_eq!(n.position(&net), n.position(&open));
        }
    }

    #[test]
    fn a_net_without_objects_or_that_view_takes_none() {
        let mut net = Net::new("plain");
        add_place(&mut net, Pos2::ZERO);
        net.views = View::ALL.to_vec();
        assert!(!take(&mut net, View::Folded));
        let (mut net, _) = model();
        net.views = vec![View::Objects];
        assert!(!take(&mut net, View::Folded) && !take(&mut net, View::Objects));
        assert_eq!(net.view, View::Objects);
    }

    #[test]
    fn a_view_laid_out_from_another_turns_its_transitions_alike() {
        use petri_core::Orientation;
        let (mut net, _) = model();
        let made = net.views_made();
        net.transitions[0].set_turn(View::Objects, &made, Orientation::Horizontal);
        assert_eq!(net.transitions[0].turn(View::Net), Orientation::Vertical);
        assert!(take(&mut net, View::Net));
        assert_eq!(net.transitions[0].turn(View::Net), Orientation::Horizontal);
    }
}
