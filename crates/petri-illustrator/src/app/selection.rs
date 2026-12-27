//! The selection and what is done with it.

use super::{App, Mode};
use crate::diagram;
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use petri_core::{Direction, ObjectId, Orientation, PlaceId};

impl App {
    pub(crate) fn delete_selection(&mut self) {
        if self.mode != Mode::Edit || self.selection.is_empty() || self.refuses_drawing() {
            return;
        }
        let items = std::mem::take(&mut self.selection);
        let links: Vec<PlaceId> = (items.iter())
            .filter_map(|s| match *s {
                Selection::Link(p) => Some(p),
                _ => None,
            })
            .collect();
        if let Some(&p) = links.iter().find(|&&p| !self.may_unlink(p)) {
            let name = self.net.qualified_place_name(p);
            self.selection = items;
            self.error(trf!(
                "The link to {name} is made in the template: delete it there.",
                name
            ));
            return;
        }
        if let [p] = links[..] {
            self.info(trf!(
                "Link deleted: {name} is a place of its own now.",
                name = self.net.place_name(p).to_owned()
            ));
        }
        // Where an input is connected is the instance's own.
        self.expected |= !links.is_empty();
        diagram::delete_all(&mut self.net, &items);
    }

    /// Whether the link of reference place `p` can be taken apart here: not one inside an
    /// instance, which its template makes, but where an input of an instance is connected.
    pub(super) fn may_unlink(&self, p: PlaceId) -> bool {
        crate::templates::may_unlink(&self.net, p)
    }

    /// Puts the selected nodes into a new Petri object and selects it.
    /// Lays out the selected nodes and objects, or the whole net with nothing selected.
    pub(crate) fn arrange(&mut self) {
        if self.mode != Mode::Edit {
            return;
        }
        let nodes = diagram::selected_nodes(&self.net, &self.selection);
        if crate::layout::arrange(&mut self.net, &nodes) {
            self.info(if nodes.is_empty() {
                tr("Net arranged (Ctrl+Z puts it back).")
            } else {
                tr("Selection arranged (Ctrl+Z puts it back).")
            });
            if nodes.is_empty() {
                self.fit_requested = true;
            }
        } else {
            self.info(tr("Already arranged."));
        }
    }

    pub(crate) fn make_object(&mut self) {
        if self.mode != Mode::Edit {
            return;
        }
        if let Some(why) = self.no_objects_here() {
            self.info(why);
            return;
        }
        // Selected objects go inside the new one whole (not those inside another selected one);
        // selected nodes outside them become its own.
        let net = &self.net;
        let picked: Vec<ObjectId> = self
            .selection
            .iter()
            .filter_map(|s| match *s {
                Selection::Object(o) if o.0 as usize >= net.objects.len() => None,
                Selection::Object(o) => Some(o),
                _ => None,
            })
            .collect();
        let objects: Vec<ObjectId> = picked
            .iter()
            .copied()
            .filter(|&o| !picked.iter().any(|&p| p != o && net.within(o, p)))
            .collect();
        let nodes: Vec<Node> = self
            .selection
            .iter()
            .filter_map(|s| match *s {
                Selection::Node(n) if n.exists(net) => Some(n),
                _ => None,
            })
            .filter(|n| {
                !n.object(net)
                    .is_some_and(|m| objects.iter().any(|&o| net.within(m, o)))
            })
            .collect();
        if nodes.is_empty() && objects.is_empty() {
            self.info(tr("Select the nodes or objects of the object first."));
            return;
        }
        // Only a finished net becomes an object; it may be changed freely after.
        let mut all = nodes.clone();
        for &o in &objects {
            all.extend(diagram::object_nodes(&self.net, o));
        }
        if let Some(problem) = self.unfinished_text(&all) {
            self.error(trf!(
                "Not a Petri object yet: {problem}.",
                problem = crate::i18n::problem(&problem)
            ));
            return;
        }
        let object = diagram::group(&mut self.net, &objects, &nodes);
        self.select(Some(Selection::Object(object)));
        let path = self.net.object_path(object);
        let parts = match (objects.len(), nodes.len()) {
            (0, n) => trf!("{n} nodes", n),
            (o, 0) => trf!("{o} objects", o),
            (o, n) => trf!("{o} objects and {n} nodes", o, n),
        };
        self.info(trf!(
            "{path} made of {parts}. Drag its name to move it; double-click the name to fold it.",
            path,
            parts
        ));
    }

    /// What keeps `nodes` from being a finished Petri object, as one sentence, or `None`.
    pub(crate) fn unfinished_text(&self, nodes: &[Node]) -> Option<String> {
        let problems = diagram::unfinished(&self.net, &self.registry, nodes);
        (!problems.is_empty()).then(|| problems.join("; "))
    }

    /// Selects just `item`, or nothing.
    pub(crate) fn select(&mut self, item: Option<Selection>) {
        self.selection = item.into_iter().collect();
    }

    /// Adds `item` to the selection, or removes it if it is already selected.
    pub(crate) fn toggle(&mut self, item: Selection) {
        if let Some(i) = self.selection.iter().position(|&s| s == item) {
            self.selection.remove(i);
        } else {
            self.selection.push(item);
        }
    }

    /// Adds items that are not selected yet.
    pub(crate) fn add_to_selection(&mut self, items: impl IntoIterator<Item = Selection>) {
        for item in items {
            if !self.selection.contains(&item) {
                self.selection.push(item);
            }
        }
    }

    pub(crate) fn is_selected(&self, item: Selection) -> bool {
        self.selection.contains(&item)
    }

    /// The selected item, if exactly one is selected.
    pub(crate) fn single(&self) -> Option<Selection> {
        match self.selection.as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    /// Turns the selected transitions between standing and lying.
    pub(crate) fn turn_selection(&mut self) {
        if self.mode != Mode::Edit {
            return;
        }
        let (view, made) = (self.net.view, self.net.views_made());
        for item in &self.selection {
            if let Selection::Node(Node::Transition(id)) = *item {
                let transition = &mut self.net.transitions[id.0 as usize];
                let turned = match transition.turn(view) {
                    Orientation::Vertical => Orientation::Horizontal,
                    Orientation::Horizontal => Orientation::Vertical,
                };
                transition.set_turn(view, &made, turned);
            }
        }
    }

    /// The selected arcs, if only arcs are selected: with nodes, the keys are about the nodes.
    fn only_arcs(&self) -> Vec<usize> {
        let arcs = self.selection.iter().map(|s| match s {
            Selection::Arc(i) => Some(*i),
            _ => None,
        });
        arcs.collect::<Option<_>>().unwrap_or_default()
    }

    /// R: the selected transitions turn, or, with only arcs selected, the arcs go the other way.
    pub(crate) fn turn_or_reverse(&mut self) {
        let arcs = self.only_arcs();
        if arcs.is_empty() {
            self.turn_selection();
            return;
        }
        if self.mode != Mode::Edit || self.refuses_drawing() {
            return;
        }
        self.status = None;
        for arc in arcs {
            if self.locked_instance(Selection::Arc(arc)).is_some() {
                self.info(tr(
                    "It belongs to a template: open the template to change it",
                ));
            } else if !diagram::reverse(&mut self.net, arc) {
                self.info(tr("The reversed arc already exists."));
            }
        }
    }

    /// Plus and minus: one token more or less in the selected places or, with only arcs selected, one
    /// more or less in the weight of the arcs.
    pub(crate) fn step_selection(&mut self, up: bool) {
        if self.mode != Mode::Edit {
            return;
        }
        // A reference stands for its place, which holds the tokens; each place counts once.
        let mut places: Vec<petri_core::PlaceId> = (self.selection.iter())
            .filter_map(|s| match *s {
                Selection::Node(Node::Place(p)) => Some(self.net.resolve(p)),
                _ => None,
            })
            .collect();
        places.sort_unstable_by_key(|p| p.0);
        places.dedup();
        let places = (places.into_iter()).map(|p| Selection::Node(Node::Place(p)));
        let arcs = self.only_arcs().into_iter().map(Selection::Arc);
        let items: Vec<Selection> = places.chain(arcs).collect();
        if !items.is_empty() && !self.shows_nodes() && self.refuses_drawing() {
            return;
        }
        if !items.is_empty() {
            self.status = None;
        }
        for item in items {
            if self.locked_instance(item).is_some() {
                self.info(tr(
                    "It belongs to a template: open the template to change it",
                ));
                continue;
            }
            let bound = match item {
                Selection::Node(Node::Place(p)) => {
                    let place = &mut self.net.places[p.0 as usize];
                    if place.tokens_symbol.is_none() {
                        let tokens = place.initial_tokens;
                        place.initial_tokens = if up {
                            tokens.saturating_add(1)
                        } else {
                            tokens.saturating_sub(1)
                        };
                    }
                    place.tokens_symbol.clone()
                }
                Selection::Arc(i) => {
                    let arc = &mut self.net.arcs[i];
                    if arc.weight_symbol.is_none() {
                        let signed = arc.direction == Direction::Input
                            && (self.registry.get(&arc.kind)).is_some_and(|k| k.signed_weight());
                        let weight = arc.only_weight();
                        *weight = next_weight(*weight, up, signed);
                    }
                    arc.weight_symbol.clone()
                }
                _ => None,
            };
            if let Some(symbol) = bound {
                self.info(trf!(
                    "It takes the value of the parameter {symbol}: change it there",
                    symbol
                ));
            }
        }
    }
}

/// The weight one step from `weight`: never zero, and at least 1 unless it may be negative.
fn next_weight(weight: i64, up: bool, signed: bool) -> i64 {
    let step = if up { 1 } else { -1 };
    match weight.saturating_add(step) {
        0 if signed => step,
        next if signed => next,
        next => next.max(1),
    }
}
