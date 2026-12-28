//! Where the copies are drawn.

use std::collections::HashMap;

use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId};

use super::{Origin, Origins, transition_id};
use crate::diagram::{self, Node, place_id};

/// Least space between copies that have no place of their own yet.
const GAP: f32 = 100.0;

/// Between the copies on both sides of those left out: room for the box that stands for them.
const LEFT_OUT: f32 = 280.0;

/// The nodes copied together: those with as many copies of the same object at the top.
type Key = (Option<ObjectId>, usize);

fn key(model: &Net, n: Node, of: usize) -> Key {
    let o = n.object(model);
    let top = o.map(|o| model.ancestors(o).last().copied().unwrap_or(o));
    (top, of)
}

fn nodes_of(from: &Origins) -> Vec<(Node, Origin)> {
    (from.places.iter())
        .map(|&o| (Node::Place(place_id(o.index)), o))
        .chain((from.transitions.iter()).map(|&o| (Node::Transition(transition_id(o.index)), o)))
        .collect()
}

/// How the copies of a ring lie: the first half one after another, each starting where the one
/// before it ends, and the others back under them, the other way round. Of a few of many copies all
/// lie in one row, with room for those left out before the last.
struct Ring {
    start: f32,
    /// From the start of a copy to that of the next one.
    step: f32,
    down: f32,
    /// How many go forwards.
    there: usize,
    count: usize,
    sampled: bool,
}

impl Ring {
    /// Of the copies of `key`, whose first lies in `rect`; `None` if they are no ring, or another
    /// node lies in the way.
    fn of(model: &Net, key: Key, rect: Rect, shown: usize, sampled: bool) -> Option<Self> {
        // Another object may be there whole.
        let sampled = sampled && shown < key.1;
        let object = key.0?;
        if model.objects[object.0 as usize].count as usize != key.1 {
            return None;
        }
        let end = model.ring_places(object).next()?;
        let start = Node::Place(model.resolve(end)).position(model).x;
        let end = Node::Place(end).position(model).x;
        let ring = Self {
            start,
            step: (end - start).abs().max(rect.width() + GAP),
            down: rect.height() + 1.5 * GAP,
            there: if sampled { shown } else { shown.div_ceil(2) },
            count: shown,
            sampled,
        };
        let whole =
            Rect::from_min_size(rect.min, Vec2::new(ring.width(), ring.down + rect.height()))
                .expand(GAP / 2.0);
        let free = diagram::nodes(model)
            .filter(|n| !n.object(model).is_some_and(|o| model.within(o, object)))
            .all(|n| !whole.contains(n.position(model)));
        free.then_some(ring)
    }

    fn width(&self) -> f32 {
        let left_out = if self.sampled { LEFT_OUT } else { 0.0 };
        self.step * self.there as f32 + left_out
    }

    /// Whether copy `k` of those drawn goes back.
    fn back(&self, k: usize) -> bool {
        k >= self.there
    }

    fn at(&self, k: usize, p: Pos2) -> Pos2 {
        if !self.back(k) {
            let left_out = if self.sampled && k + 1 == self.count {
                LEFT_OUT
            } else {
                0.0
            };
            return p + Vec2::new(self.step * k as f32 + left_out, 0.0);
        }
        let slot = (self.count - 1 - k) as f32;
        let end = self.start + (slot + 1.0) * self.step;
        Pos2::new(end - (p.x - self.start), p.y + self.down)
    }
}

/// Where the copies go that were not placed yet: the first where the model has it, each other
/// beside all that is there, as a whole; those of a ring in a ring.
pub(super) fn spots(model: &Net, from: &mut Origins) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    let mut right = f32::NEG_INFINITY;
    for n in diagram::nodes(model) {
        right = right.max(n.position(model).x);
    }
    let all = nodes_of(from);
    // The box of the first copy of each group, and the copies there are drawn of it: of one only
    // a place another leads to may be.
    let mut groups: Vec<(Key, Rect, Vec<usize>)> = Vec::new();
    for &(n, o) in all.iter().filter(|(_, o)| !o.single()) {
        let key = key(model, n, o.of);
        let at = n.position(model);
        let whole = !from.sampled || matches!(n, Node::Transition(_));
        let i = groups
            .iter()
            .position(|(k, ..)| *k == key)
            .unwrap_or_else(|| {
                groups.push((key, Rect::from_min_max(at, at), Vec::new()));
                groups.len() - 1
            });
        groups[i].1.extend_with(at);
        if whole && !groups[i].2.contains(&o.copy) {
            groups[i].2.push(o.copy);
        }
    }
    let mut rings = HashMap::new();
    let mut shifts = HashMap::new();
    for (key, rect, mut copies) in groups {
        copies.sort_unstable();
        if let Some(ring) = Ring::of(model, key, rect, copies.len(), from.sampled) {
            right = right.max(rect.left() + ring.width());
            rings.insert(key, (ring, copies));
            continue;
        }
        for copy in copies.into_iter().filter(|&c| c > 0) {
            if copy > 2 && from.sampled {
                right += LEFT_OUT - GAP;
            }
            shifts.insert((key, copy), Vec2::new(right + GAP - rect.left(), 0.0));
            right += GAP + rect.width();
        }
    }
    let ring_of = |n: Node, o: Origin| {
        let (ring, copies) = rings.get(&key(model, n, o.of)).filter(|_| !o.single())?;
        // A copy not drawn whole follows the one before it.
        let k = copies.iter().position(|&c| c == o.copy);
        Some((ring, k))
    };
    let mut at = all.iter().map(|&(n, o)| {
        let p = n.position(model);
        let at = match ring_of(n, o) {
            Some((ring, Some(k))) => ring.at(k, p),
            Some((ring, None)) => p + Vec2::new(ring.step * o.copy as f32, 0.0),
            None => match shifts.get(&(key(model, n, o.of), o.copy)) {
                Some(&shift) => p + shift,
                None if o.copy > 0 => p + Vec2::new(GAP * o.copy as f32, 0.0),
                None => p,
            },
        };
        <[f32; 2]>::from(at)
    });
    let places = at.by_ref().take(from.places.len()).collect();
    let transitions = at.collect();
    for (o, &(n, _)) in (from.transitions.iter_mut()).zip(&all[from.places.len()..]) {
        o.mirrored = ring_of(n, *o).is_some_and(|(ring, k)| k.is_some_and(|k| ring.back(k)));
    }
    (places, transitions)
}

/// Where copies of an object are not drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Gap {
    /// Of a ring the places where the third copy starts and the last one, else the nearest nodes
    /// of the second and the last.
    pub(crate) ends: [Node; 2],
    /// Whether the copies left out lead from the one end to the other.
    pub(crate) ring: bool,
    /// The numbers, from 1, of the first and the last one left out.
    pub(crate) copies: [usize; 2],
}

pub(super) fn gaps(model: &Net, net: &Net, from: &Origins) -> Vec<Gap> {
    if !from.sampled {
        return Vec::new();
    }
    let drawn: Vec<(Node, Node, Origin)> = (nodes_of(from).into_iter().enumerate())
        .map(|(i, (n, o))| {
            let here = match n {
                Node::Place(_) => Node::Place(place_id(i)),
                Node::Transition(_) => Node::Transition(transition_id(i - from.places.len())),
            };
            (here, n, o)
        })
        .collect();
    let mut found = Vec::new();
    for (i, object) in model.objects.iter().enumerate() {
        let object_id = ObjectId(u32::try_from(i).unwrap_or(u32::MAX));
        let count = object.count as usize;
        // Those of an object in another ×N are drawn many times.
        if count < 5 || model.counted_around(object.parent).is_some() {
            continue;
        }
        let of = |copy: usize| {
            (drawn.iter()).filter(move |(_, n, o)| {
                o.of == count
                    && o.copy == copy
                    && model.counted_around(n.object(model)) == Some(object_id)
            })
        };
        let start = (model.ring_places(object_id).next()).map(|p| Node::Place(model.resolve(p)));
        let start_of = |copy| of(copy).find(|(_, n, _)| Some(*n) == start);
        if let (Some(a), Some(b)) = (start_of(2), start_of(count - 1)) {
            found.push(Gap {
                ends: [a.0, b.0],
                ring: true,
                copies: [3, count - 1],
            });
            continue;
        }
        let pairs = of(1).flat_map(|a| of(count - 1).map(move |b| [a.0, b.0]));
        let far = |[a, b]: &[Node; 2]| a.position(net).distance(b.position(net));
        let nearest = pairs.min_by(|a, b| far(a).total_cmp(&far(b)));
        found.extend(nearest.map(|ends| Gap {
            ends,
            ring: false,
            copies: [3, count - 1],
        }));
    }
    found
}
