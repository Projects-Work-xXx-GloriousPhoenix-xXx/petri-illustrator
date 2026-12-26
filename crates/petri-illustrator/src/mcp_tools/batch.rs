//! Elements by id, by name and by the keys of a batch.

use super::{index, place_name, transition_name};
use crate::diagram;
use crate::diagram::Node;
use petri_core::{Net, ObjectId};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Item {
    Place(usize),
    Transition(usize),
    Arc(usize),
    Object(usize),
}

impl Item {
    pub(super) fn id(self) -> String {
        match self {
            Self::Place(i) => format!("p{i}"),
            Self::Transition(i) => format!("t{i}"),
            Self::Arc(i) => format!("a{i}"),
            Self::Object(i) => format!("o{i}"),
        }
    }

    pub(crate) fn node(self) -> Option<Node> {
        match self {
            Self::Place(i) => Some(Node::Place(diagram::place_id(i))),
            Self::Transition(i) => Some(Node::Transition(diagram::transition_id(i))),
            _ => None,
        }
    }
}

/// A batch of edits on a net: ids of the revision read are mapped to where the elements are
/// now, as removals shift them.
/// Makes an element of one kind from its index.
type MakeItem = fn(usize) -> Item;

pub(crate) struct Batch {
    /// Where each element of the revision read is now, `None` once removed.
    pub(super) places: Vec<Option<usize>>,
    pub(super) transitions: Vec<Option<usize>>,
    pub(super) arcs: Vec<Option<usize>>,
    pub(super) objects: Vec<Option<usize>>,
    /// New elements by the keys given them.
    pub(super) keys: Vec<(String, Item)>,
    /// Editing a template's net.
    pub(super) template: bool,
    /// The objects this batch made, where they are now (`None` once removed). Each must be a
    /// finished Petri object when the batch ends, as an object made in the window must be.
    pub(super) made: Vec<Option<usize>>,
}

impl Batch {
    pub(crate) fn new(net: &Net, template: bool) -> Self {
        let all = |n: usize| (0..n).map(Some).collect();
        Self {
            places: all(net.places.len()),
            transitions: all(net.transitions.len()),
            arcs: all(net.arcs.len()),
            objects: all(net.objects.len()),
            keys: Vec::new(),
            template,
            made: Vec::new(),
        }
    }

    /// The element `name` stands for.
    pub(crate) fn item(&self, net: &Net, name: &str) -> Result<Item, String> {
        if let Some((_, item)) = self.keys.iter().find(|(k, _)| k == name) {
            return Ok(*item);
        }
        let mut chars = name.chars();
        if let (Some(kind), Ok(i)) = (chars.next(), chars.as_str().parse::<usize>()) {
            let (map, make): (&[Option<usize>], MakeItem) = match kind {
                'p' => (&self.places, Item::Place),
                't' => (&self.transitions, Item::Transition),
                'a' => (&self.arcs, Item::Arc),
                'o' => (&self.objects, Item::Object),
                _ => (&[], Item::Place),
            };
            if matches!(kind, 'p' | 't' | 'a' | 'o') {
                return match map.get(i) {
                    Some(Some(now)) => Ok(make(*now)),
                    Some(None) => Err(format!("`{name}` was removed earlier in this batch")),
                    None => Err(format!("there is no `{name}` in the revision read")),
                };
            }
        }
        // By name: plain or qualified.
        let mut found = Vec::new();
        for (i, p) in net.places.iter().enumerate() {
            if p.name == name || place_name(net, i) == name {
                found.push(Item::Place(i));
            }
        }
        for (i, t) in net.transitions.iter().enumerate() {
            if t.name == name || transition_name(net, i) == name {
                found.push(Item::Transition(i));
            }
        }
        for (i, o) in net.objects.iter().enumerate() {
            if o.name == name {
                found.push(Item::Object(i));
            }
        }
        match found.as_slice() {
            [one] => Ok(*one),
            [] => Err(format!("nothing is named `{name}`")),
            several => Err(format!(
                "`{name}` names several elements ({}): use an id",
                several
                    .iter()
                    .map(|i| i.id())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    pub(crate) fn place(&self, net: &Net, name: &str) -> Result<usize, String> {
        match self.item(net, name)? {
            Item::Place(i) => Ok(i),
            other => Err(format!("`{name}` is {}, not a place", other.id())),
        }
    }

    pub(crate) fn object(&self, net: &Net, name: &str) -> Result<usize, String> {
        match self.item(net, name)? {
            Item::Object(i) => Ok(i),
            other => Err(format!("`{name}` is {}, not a Petri object", other.id())),
        }
    }

    pub(super) fn remember(&mut self, op: &Value, item: Item) -> Result<(), String> {
        if let Some(key) = op.get("key").and_then(Value::as_str) {
            if self.keys.iter().any(|(k, _)| k == key) {
                return Err(format!("key `{key}` is given twice"));
            }
            self.keys.push((key.to_owned(), item));
        }
        Ok(())
    }

    /// Shifts what is after `removed` (of its kind) down by one.
    pub(super) fn removed(&mut self, removed: Item) {
        let shift = |slot: &mut Option<usize>, i: usize| match *slot {
            Some(x) if x == i => *slot = None,
            Some(x) if x > i => *slot = Some(x - 1),
            _ => {}
        };
        let (map, i) = match removed {
            Item::Place(i) => (&mut self.places, i),
            Item::Transition(i) => (&mut self.transitions, i),
            Item::Arc(i) => (&mut self.arcs, i),
            Item::Object(i) => (&mut self.objects, i),
        };
        map.iter_mut().for_each(|slot| shift(slot, i));
        if matches!(removed, Item::Object(_)) {
            self.made.iter_mut().for_each(|slot| shift(slot, i));
        }
        self.keys.retain_mut(|(_, item)| {
            let (same, x) = match item {
                Item::Place(x) => (matches!(removed, Item::Place(_)), x),
                Item::Transition(x) => (matches!(removed, Item::Transition(_)), x),
                Item::Arc(x) => (matches!(removed, Item::Arc(_)), x),
                Item::Object(x) => (matches!(removed, Item::Object(_)), x),
            };
            if !same {
                return true;
            }
            if *x == i {
                return false;
            }
            if *x > i {
                *x -= 1;
            }
            true
        });
    }

    fn remove_arc(&mut self, net: &mut Net, i: usize) {
        net.arcs.remove(i);
        self.removed(Item::Arc(i));
    }

    fn remove_arcs_where(&mut self, net: &mut Net, doomed: impl Fn(&petri_core::Arc) -> bool) {
        while let Some(i) = net.arcs.iter().rposition(&doomed) {
            self.remove_arc(net, i);
        }
    }

    pub(super) fn remove(
        &mut self,
        net: &mut Net,
        item: Item,
        with_nodes: bool,
    ) -> Result<(), String> {
        match item {
            Item::Arc(i) => self.remove_arc(net, i),
            Item::Transition(i) => {
                let t = diagram::transition_id(i);
                self.remove_arcs_where(net, |a| a.transition == t);
                net.remove_transition(t).map_err(|e| e.to_string())?;
                self.removed(item);
            }
            Item::Place(i) => {
                let p = diagram::place_id(i);
                // Reference places standing for it go with it.
                if let Some(r) = net.places.iter().rposition(|q| q.reference == Some(p)) {
                    self.remove(net, Item::Place(r), false)?;
                    let i = if r < i { i - 1 } else { i };
                    return self.remove(net, Item::Place(i), false);
                }
                self.remove_arcs_where(net, |a| a.place == p);
                net.remove_place(p).map_err(|e| e.to_string())?;
                self.removed(item);
            }
            Item::Object(i) => {
                let o = ObjectId(index(i));
                if with_nodes {
                    while let Some(node) = diagram::members(net, o).pop() {
                        let item = match node {
                            Node::Place(p) => Item::Place(p.0 as usize),
                            Node::Transition(t) => Item::Transition(t.0 as usize),
                        };
                        self.remove(net, item, false)?;
                    }
                }
                net.remove_object(o).map_err(|e| e.to_string())?;
                self.removed(item);
            }
        }
        Ok(())
    }
}

/// Refuses a batch that leaves an object it made unfinished: only a finished net becomes a Petri
/// object, as in the window (it may be changed freely after, by later batches).
pub(super) fn unfinished_objects(
    net: &Net,
    batch: &Batch,
    registry: &petri_core::ArcKindRegistry,
) -> Result<(), String> {
    for o in batch.made.iter().flatten() {
        let nodes = diagram::object_nodes(net, ObjectId(index(*o)));
        let problems = diagram::unfinished(net, registry, &nodes);
        if !problems.is_empty() {
            return Err(format!(
                "{} (made by add_object) is not a finished Petri object: {}. Every transition \
                 needs an input arc that consumes tokens and an output arc; every place needs an \
                 arc. Give it its nodes and arcs in the same batch. Nothing was changed.",
                net.objects[*o].name,
                problems.join("; ")
            ));
        }
    }
    Ok(())
}
