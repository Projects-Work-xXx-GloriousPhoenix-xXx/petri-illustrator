//! Instances of one template that follow each other in a ring, or in a chain: the end of each one
//! is a reference to the start of the next. As one object ×N they lead to the next copy.

use std::collections::HashMap;

use petri_core::{Net, ObjectId, PlaceId};

use super::NodeKey;
use super::merge::by_key;
use crate::diagram::Node;

pub(super) struct Ring {
    /// The objects as they follow each other: from the first one asked for, or from the head of a
    /// chain.
    pub(super) order: Vec<ObjectId>,
    /// What stands for a place of the next one, and which place of it.
    pub(super) ends: HashMap<NodeKey, NodeKey>,
}

/// The ring or the chain `objects` make, if all their links to each other are of it.
pub(super) fn ring(net: &Net, objects: &[ObjectId]) -> Option<Ring> {
    if objects.len() < 2 || objects.iter().any(|o| net.objects[o.0 as usize].count != 1) {
        return None;
    }
    let parts: Vec<_> = objects.iter().map(|&o| by_key(net, o)).collect();
    let mut owner: HashMap<PlaceId, (usize, &NodeKey)> = HashMap::new();
    for (i, part) in parts.iter().enumerate() {
        for (key, node) in part {
            if let Node::Place(p) = node {
                owner.insert(*p, (i, key));
            }
        }
    }
    let mut next: Vec<Option<usize>> = vec![None; parts.len()];
    let mut ends: HashMap<NodeKey, NodeKey> = HashMap::new();
    for (i, part) in parts.iter().enumerate() {
        for (key, node) in part {
            let Node::Place(p) = *node else { continue };
            let place = &net.places[p.0 as usize];
            let Some(&(to, start)) = place.reference.and_then(|r| owner.get(&r)) else {
                continue;
            };
            // One of its own copies has another number inside an object ×N in it.
            let counted = |p: PlaceId| net.counted_around(net.places[p.0 as usize].object);
            if to == i
                || next[i].is_some_and(|other| other != to)
                || ends.get(key).is_some_and(|other| other != start)
                || counted(p).is_some()
                || place.reference.and_then(counted).is_some()
            {
                return None;
            }
            next[i] = Some(to);
            ends.insert(*key, *start);
        }
    }
    // Every end leads to the next one; those of the last of a chain, out of it.
    for (i, part) in parts.iter().enumerate() {
        for key in ends.keys() {
            let Some(Node::Place(p)) = part.get(key) else {
                return None;
            };
            let to = net.places[p.0 as usize].reference?;
            if owner.get(&to).map(|(to, _)| *to) != next[i] {
                return None;
            }
        }
    }
    let led_to = |i: usize| next.contains(&Some(i));
    let head = (0..parts.len()).find(|&i| !led_to(i)).unwrap_or(0);
    let mut at = Some(head);
    let mut order = Vec::new();
    while let Some(i) = at.filter(|&i| !order.contains(&objects[i])) {
        order.push(objects[i]);
        at = next[i];
    }
    // Round to the first, or out.
    let whole = order.len() == objects.len() && at.is_none_or(|i| i == head);
    whole.then_some(Ring { order, ends })
}
