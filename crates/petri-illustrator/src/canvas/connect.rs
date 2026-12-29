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
                    "An output arc is standard, or of all tokens if its transition takes all tokens \
                     of a place, so a standard arc was drawn.",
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
    pub(crate) fn link(&mut self, a: PlaceId, b: PlaceId) {
        // One place already: only its line may change.
        let same = self.net.resolve(a) == self.net.resolve(b);
        if !same && self.link_next_copy(a, b) {
            return;
        }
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

    /// A line between two places of one object ×N: the first stands for the other in the next
    /// copy, so that the copies follow each other in a ring. Returns whether it was one.
    fn link_next_copy(&mut self, a: PlaceId, b: PlaceId) -> bool {
        let (mut from, mut to) = (a, b);
        let net = &self.net;
        if self.tab.is_some()
            || Node::Place(a).object(net) != Node::Place(b).object(net)
            || (net.next_copy_between(a, b).or(net.next_copy_between(b, a))).is_none()
        {
            return false;
        }
        // The one that is a reference or an input already is what stands for the other.
        let ready =
            |p: PlaceId| net.places[p.0 as usize].reference.is_some() || self.unconnected_input(p);
        if ready(b) && !ready(a) {
            (from, to) = (b, a);
        }
        let instance = (Node::Place(from).object(net))
            .is_some_and(|o| crate::templates::instance_root(net, o).is_some());
        if instance && !crate::templates::may_unlink(net, from) && !self.may_be_input(from) {
            return false;
        }
        if !diagram::link_next(&mut self.net, from, to) {
            self.error(tr(
                "Both places have tokens, or another place stands for the first: it cannot stand \
                 for one of the next copy.",
            ));
            return true;
        }
        if instance {
            self.mark_input(from);
            self.expected = true;
        }
        self.select(Some(Selection::Node(Node::Place(from))));
        let (from, to) = (self.net.place_name(from), self.net.place_name(to));
        let text = trf!(
            "{from} of each copy is now {to} of the next one, and of the last copy, of the first.",
            from,
            to
        );
        self.info(text);
        true
    }

    /// Whether `p` is a place of an instance that its template could have as an input.
    fn may_be_input(&self, p: PlaceId) -> bool {
        let place = &self.net.places[p.0 as usize];
        place.reference.is_none()
            && place.role.is_some()
            && (place
                .object
                .and_then(|o| self.net.objects.get(o.0 as usize)))
            .is_some_and(|o| o.template.is_some())
    }

    /// Makes `p`, a place of an instance, an input of its template.
    fn mark_input(&mut self, p: PlaceId) {
        let place = &self.net.places[p.0 as usize];
        let (Some(o), Some(role)) = (place.object, place.role) else {
            return;
        };
        let name = self.net.objects[o.0 as usize].template.clone();
        let template = (self.net.templates.iter_mut()).find(|t| Some(&t.name) == name.as_ref());
        if let Some(template) = template
            && !template.inputs.contains(&role)
        {
            template.inputs.push(role);
            template.inputs.sort_unstable();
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
