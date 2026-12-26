//! Joining two nodes: an arc, or a link between places.

use crate::app::App;
use crate::diagram;
use crate::diagram::{Connect, Link, Node, Selection};
use crate::i18n::{tr, trf};
use petri_core::PlaceId;

impl App {
    pub(super) fn connect(&mut self, from: Node, to: Node) {
        if let (Node::Place(a), Node::Place(b)) = (from, to) {
            self.link(a, b);
            return;
        }
        // A port of a folded object links to places only: its arcs are inside.
        if !from.visible(&self.net) || !to.visible(&self.net) {
            self.error(tr(
                "A folded object's port links to places. Unfold the object to draw arcs.",
            ));
            return;
        }
        match diagram::connect(&mut self.net, from, to, self.arc_kind) {
            Connect::Added(i) => {
                self.select(Some(Selection::Arc(i)));
                self.status = None;
            }
            Connect::AddedStandardOutput(i) => {
                self.select(Some(Selection::Arc(i)));
                self.info(tr(
                    "Output arcs are always standard, so a standard arc was drawn.",
                ));
            }
            Connect::WeightAdded(i) => {
                self.select(Some(Selection::Arc(i)));
                let weight = self.net.arcs[i].weight;
                self.info(trf!(
                    "The arc was there already: its weight is now {weight}.",
                    weight
                ));
            }
            Connect::SameKindOfNode => {
                self.error(tr("An arc joins a place and a transition."));
            }
        }
    }

    /// A line from a place to a place: links a reference place to the other one.
    pub(super) fn link(&mut self, a: PlaceId, b: PlaceId) {
        // One place already: only its line may change.
        let same = self.net.resolve(a) == self.net.resolve(b);
        // An input of an instance that is not connected yet is a place of its own.
        for (input, other) in [(a, b), (b, a)] {
            if !same
                && self.unconnected_input(input)
                && Node::Place(other).object(&self.net) != Node::Place(input).object(&self.net)
            {
                let place = self.net.resolve(other);
                diagram::connect_reference(&mut self.net, input, other);
                self.expected = true;
                self.select(Some(Selection::Node(Node::Place(input))));
                let name = self.net.qualified_place_name(place);
                self.info(trf!("The input is connected to {name}.", name));
                return;
            }
        }
        // A place of an instance that is not an input yet: it becomes one (in the other
        // instances it stays a place of their own). The place the line starts from first.
        if self.tab.is_none() && !same {
            for (input, other) in [(a, b), (b, a)] {
                if let Some(text) = self.make_input(input, other) {
                    self.select(Some(Selection::Node(Node::Place(input))));
                    self.info(text);
                    return;
                }
            }
        }
        match diagram::link(&mut self.net, a, b) {
            Link::Linked { reference, place } => {
                self.select(Some(Selection::Node(Node::Place(reference))));
                let name = self.net.qualified_place_name(place);
                self.info(trf!("The reference place now stands for {name}.", name));
            }
            Link::Joined { reference, place } => {
                self.select(Some(Selection::Node(Node::Place(reference))));
                let name = self.net.qualified_place_name(place);
                self.info(trf!("Linked: this place now stands for {name}, one place with one marking; each keeps its name.", name));
            }
            Link::Redrawn { reference, place } => {
                self.select(Some(Selection::Link(reference)));
                let from = self.net.qualified_place_name(reference);
                let name = self.net.qualified_place_name(place);
                self.info(trf!("The line of {from} now goes to {name}.", from, name));
            }
            Link::Already => self.info(tr("These places are linked already.")),
            Link::BothReal => self.error(tr(
                "An arc joins a place and a transition. Places link only between different \
                 objects: draw the line from a place of one object to a place of another.",
            )),
            Link::BothMarked => self.error(tr(
                "Both places have tokens: a linked place has one marking. Leave tokens in only \
                 one of them, then draw the line again.",
            )),
        }
    }

    /// Makes place `p` of an instance an input of its template, connected to `other`, if `p`
    /// is a place of its own and `other` is outside its object. Returns what to say.
    fn make_input(&mut self, p: PlaceId, other: PlaceId) -> Option<String> {
        let place = &self.net.places[p.0 as usize];
        let o = place.object?;
        let role = place.role?;
        if place.reference.is_some() || Node::Place(other).object(&self.net) == Some(o) {
            return None;
        }
        let name = self.net.objects[o.0 as usize].template.clone()?;
        let template = self.net.templates.iter_mut().find(|t| t.name == name)?;
        if !template.inputs.contains(&role) {
            template.inputs.push(role);
            template.inputs.sort_unstable();
        }
        let target = self.net.resolve(other);
        diagram::connect_reference(&mut self.net, p, other);
        self.expected = true;
        let place_name = self.net.places[p.0 as usize].name.clone();
        let object = self.net.objects[o.0 as usize].name.clone();
        Some(trf!(
            "{place_name} is now an input of template {name}: in {object} it stands for {a}. Other instances keep it as a place of their own until connected.",
            place_name,
            name,
            object,
            a = self.net.qualified_place_name(target)
        ))
    }

    /// Whether `p` is an input of a template instance that is not connected.
    fn unconnected_input(&self, p: PlaceId) -> bool {
        let place = &self.net.places[p.0 as usize];
        place.reference.is_none()
            && place.object.is_some_and(|o| {
                crate::templates::template_of(&self.net, o)
                    .is_some_and(|t| place.role.is_some_and(|r| t.inputs.contains(&r)))
            })
    }
}
