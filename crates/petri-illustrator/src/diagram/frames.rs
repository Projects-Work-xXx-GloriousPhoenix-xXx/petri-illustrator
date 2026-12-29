//! The frames of Petri objects.

use super::{COLLAPSED_SIZE, FRAME_GRID, FRAME_PADDING, FRAME_TITLE, MOST_SIZE, members, nodes};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{LabelPosition, Net, ObjectId, TransitionId};
use std::collections::HashMap;

/// The outermost collapsed object among `o` and the objects around it. The view of the net has
/// no objects to fold.
pub(crate) fn folded(net: &Net, o: ObjectId) -> Option<ObjectId> {
    if net.view == petri_core::View::Net {
        return None;
    }
    std::iter::once(o)
        .chain(net.ancestors(o))
        .rfind(|x| net.objects.get(x.0 as usize).is_some_and(|x| x.collapsed))
}

/// The boxes behind that of an object there are `count` of, the farthest first: one for two of it,
/// two for more.
pub(crate) fn stacked(front: Rect, count: u32) -> impl Iterator<Item = Rect> {
    const STEP: Vec2 = Vec2::new(5.0, -5.0);
    let behind = count.saturating_sub(1).min(2);
    (1..=behind)
        .rev()
        .map(move |k| front.translate(STEP * k as f32))
}

/// How an object is drawn: a frame around its nodes, or a box if it is collapsed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    pub(crate) object: ObjectId,
    /// Around the nodes, or the collapsed box.
    pub(crate) rect: Rect,
    /// The band with the name: above the frame, or the whole collapsed box.
    pub(crate) title: Rect,
    pub(crate) collapsed: bool,
}

/// The box around the nodes of object `o`, without padding.
pub(super) fn member_bounds(net: &Net, o: ObjectId) -> Option<Rect> {
    let mut bounds = Rect::NOTHING;
    for node in members(net, o) {
        bounds = bounds.union(node.shape(net).bounds());
    }
    // An empty object has no frame.
    bounds.is_finite().then_some(bounds)
}

/// Frames of the objects that have nodes, outer ones first (later ones on top). An object's
/// frame holds the frames of the objects inside it; nothing inside a collapsed object has one.
/// The view of the net has none.
pub(crate) fn frames(net: &Net) -> Vec<Frame> {
    if net.view == petri_core::View::Net {
        return Vec::new();
    }
    let frames = frames_with(net, &HashMap::new());
    if frames.iter().all(|f| !f.collapsed) {
        return frames;
    }
    // Then the boxes with room for their ports.
    let links = crate::links::drawing(net, &frames);
    let sizes = (frames.iter().filter(|f| f.collapsed))
        .map(|f| {
            let size = |ports| crate::links::box_size(net, f.object, ports);
            let least = size(&links.ports).max(size(&links.unmoved));
            // Not past what a drawing holds, whatever a file says.
            let chosen = (net.objects[f.object.0 as usize].folded_size)
                .filter(|s| s.iter().all(|x| x.is_finite()))
                .map_or(Vec2::ZERO, |[w, h]| {
                    (Vec2::new(w, h).min(Vec2::splat(MOST_SIZE)) / FRAME_GRID).round() * FRAME_GRID
                });
            (f.object, least.max(chosen))
        })
        .collect();
    frames_with(net, &sizes)
}

/// The place of the label of a transition with more lines than the padding of a frame has room for:
/// its name and what is written under it.
fn long_label(net: &Net, t: TransitionId) -> Option<Rect> {
    let transition = &net.transitions[t.0 as usize];
    let of_colours = (transition.by_colour.values())
        .filter(|own| own.delay.is_some() || own.priority.is_some())
        .count();
    let lines = 1
        + usize::from(transition.delay.mean() != 0.0 || transition.symbols.delay.is_some())
        + usize::from((transition.probability - 1.0).abs() > 0.0)
        + of_colours;
    let priority = transition.priority != 0 || (lines == 2 && super::priority_decides(net, t));
    let lines = lines + usize::from(priority);
    if lines < 3 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let height = 23.0 + 12.5 * (lines - 1) as f32;
    let bar = super::Node::Transition(t).shape(net).bounds();
    match transition.label {
        LabelPosition::East | LabelPosition::West => None,
        LabelPosition::North | LabelPosition::NorthEast | LabelPosition::NorthWest => Some(
            Rect::from_min_max(bar.min - Vec2::new(0.0, height), bar.right_top()),
        ),
        _ => Some(Rect::from_min_max(
            bar.left_bottom(),
            bar.max + Vec2::new(0.0, height),
        )),
    }
}

/// The frames, with boxes of these `sizes`.
fn frames_with(net: &Net, sizes: &HashMap<ObjectId, Vec2>) -> Vec<Frame> {
    let id = |i: usize| ObjectId(u32::try_from(i).unwrap_or(u32::MAX));
    let depth: Vec<usize> = (0..net.objects.len())
        .map(|i| net.ancestors(id(i)).len())
        .collect();
    // Inner objects first: an object's frame goes round theirs.
    let mut order: Vec<usize> = (0..net.objects.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(depth[i]));
    let mut made: HashMap<ObjectId, Frame> = HashMap::new();
    // What the frames need for long labels too; a box is where the nodes are, whatever is written.
    let mut labels: HashMap<ObjectId, Rect> = HashMap::new();
    for i in 0..net.transitions.len() {
        let t = TransitionId(u32::try_from(i).unwrap_or(u32::MAX));
        if let (Some(o), Some(label)) = (net.transitions[i].object, long_label(net, t)) {
            let of = labels.entry(o).or_insert(Rect::NOTHING);
            *of = of.union(label);
        }
    }
    for i in order {
        let object = id(i);
        let mut bounds = member_bounds(net, object).unwrap_or(Rect::NOTHING);
        for child in net.children(Some(object)) {
            if let Some(f) = made.get(&child) {
                bounds = bounds.union(f.rect.union(f.title));
            }
        }
        // An empty object has no frame.
        if !bounds.is_finite() {
            continue;
        }
        let collapsed = net.objects[i].collapsed;
        let (rect, title) = if collapsed {
            let size = sizes.get(&object).copied().unwrap_or(COLLAPSED_SIZE);
            // Where a box of the least size lies, grown evenly both ways: boxes in a line stay in
            // it. An odd grid square goes to the right or down.
            let min = (bounds.center() - COLLAPSED_SIZE / 2.0) / FRAME_GRID;
            let grown = ((size - COLLAPSED_SIZE) / (2.0 * FRAME_GRID)).floor();
            let min = Pos2::new(min.x.round() - grown.x, min.y.round() - grown.y) * FRAME_GRID;
            let rect = Rect::from_min_size(min, size);
            (rect, rect)
        } else {
            // Out to the next lines of the grid.
            let mut rect = bounds.expand(FRAME_PADDING);
            if let Some(labels) = labels.get(&object) {
                rect = rect.union(*labels);
            }
            let rect = Rect::from_min_max(
                (rect.min / FRAME_GRID).floor() * FRAME_GRID,
                (rect.max / FRAME_GRID).ceil() * FRAME_GRID,
            );
            let title = Rect::from_min_max(
                Pos2::new(rect.min.x, rect.min.y - FRAME_TITLE),
                Pos2::new(rect.max.x, rect.min.y),
            );
            (rect, title)
        };
        made.insert(
            object,
            Frame {
                object,
                rect,
                title,
                collapsed,
            },
        );
    }
    let mut frames: Vec<Frame> = made
        .into_values()
        .filter(|f| {
            net.ancestors(f.object)
                .iter()
                .all(|a| !net.objects[a.0 as usize].collapsed)
        })
        .collect();
    frames.sort_by_key(|f| (depth[f.object.0 as usize], f.object.0));
    frames
}

/// Centre of the box around all nodes, if there are any.
pub(crate) fn center(net: &Net) -> Option<Pos2> {
    bounds(net).map(|b| b.center())
}

/// The box around the centres of all nodes, if there are any.
pub(crate) fn bounds(net: &Net) -> Option<Rect> {
    let mut bounds = Rect::NOTHING;
    for node in nodes(net) {
        bounds.extend_with(node.position(net));
    }
    bounds.is_finite().then_some(bounds)
}
