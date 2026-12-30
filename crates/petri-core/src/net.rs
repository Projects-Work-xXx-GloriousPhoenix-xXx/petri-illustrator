mod arc;
mod colours;
mod crossing;
mod editing;
mod firing;
mod marking;
mod node;
mod numbers;
mod object;
mod view;

#[cfg(test)]
mod tests;

use crate::{Error, Symbol};
use serde::{Deserialize, Serialize};

pub use arc::{Arc, ArcBends, ArcEnds, ArcLook, Direction};
pub use colours::{ArcColours, ColourValues, TokenColour, Unfolded};
pub use crossing::{CrossingLook, CrossingStyle, LineId};
pub use firing::Taken;
pub use marking::Marking;
pub use node::{Delay, Place, PlaceId, Transition, TransitionId};
pub use numbers::{NumberSource, Numbers, PerUnit, TakenFirst};
pub use object::{ObjectId, Parameter, ParameterTarget, ParameterValue, PetriObject, Template};
pub use view::{
    CopyLook, LabelPosition, Layouts, LinkLine, NodeColors, Orientation, PortSpot, Route, Side,
    View,
};

/// A place/transition net. Ids are indices: removing a node shifts the ids of the nodes after it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Net {
    pub name: String,
    pub places: Vec<Place>,
    pub transitions: Vec<Transition>,
    pub arcs: Vec<Arc>,
    /// Petri objects, if the net is divided into them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<PetriObject>,
    /// Templates of Petri objects. Not used by the firing rules: their instances are in the net.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<Template>,
    /// Symbolic parameters: named numbers that fields are bound to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<Symbol>,
    /// The colours tokens may have, besides plain ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colours: Vec<TokenColour>,
    /// When a run that is wound on stops; empty if there is no such condition.
    #[serde(default, skip_serializing_if = "crate::Group::is_empty")]
    pub stop_when: crate::Group,
    /// What a timed run collects of single tokens.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub token_times: Vec<crate::TokenTime>,
    /// The view the nodes' positions are of.
    #[serde(default, skip_serializing_if = "is_objects")]
    pub view: View,
    /// The views the user has made, of the three there may be. Empty in a net that does not say
    /// (a file of an older version or another program): see [`Net::views_made`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<View>,
    /// The crossings of lines that have a style of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crossings: Vec<CrossingLook>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference
fn is_objects(v: &View) -> bool {
    *v == View::Objects
}

/// `net[id]` for a place, a transition or an object. As any index, it panics if there is none;
/// see [`Net::transition`] for a check.
macro_rules! index {
    ($id:ty, $field:ident, $item:ty) => {
        impl std::ops::Index<$id> for Net {
            type Output = $item;

            fn index(&self, id: $id) -> &$item {
                &self.$field[id.0 as usize]
            }
        }

        impl std::ops::IndexMut<$id> for Net {
            fn index_mut(&mut self, id: $id) -> &mut $item {
                &mut self.$field[id.0 as usize]
            }
        }
    };
}

index!(PlaceId, places, Place);

index!(TransitionId, transitions, Transition);

index!(ObjectId, objects, PetriObject);

impl Net {
    /// Whether it has something only a Petri-object model has: objects, templates or references.
    #[must_use]
    pub fn is_object_model(&self) -> bool {
        !self.objects.is_empty()
            || !self.templates.is_empty()
            || self.places.iter().any(|p| p.reference.is_some())
    }

    /// The views it has, in the order of [`View::ALL`]. A net that does not say has those it
    /// keeps a layout for: a plain net the view of the net, an object model that of the objects.
    #[must_use]
    pub fn views_made(&self) -> Vec<View> {
        let model = self.is_object_model();
        let made = |v: View| {
            if !self.views.is_empty() {
                return self.views.contains(&v) || (model && v == View::Objects);
            }
            match v {
                View::Objects => model,
                View::Net => {
                    !model
                        || self.view == View::Net
                        || self.places.iter().any(|p| p.layouts.net.is_some())
                        || self.transitions.iter().any(|t| t.layouts.net.is_some())
                }
                View::Folded => {
                    model
                        && (self.view == View::Folded
                            || self.objects.iter().any(|o| o.folded_offset.is_some()))
                }
            }
        };
        View::ALL.into_iter().filter(|&v| made(v)).collect()
    }

    /// Whether it has `view` (see [`Net::views_made`]).
    #[must_use]
    pub fn has_view(&self, view: View) -> bool {
        self.views_made().contains(&view)
    }

    /// An empty net.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// The objects `object` lies inside, nearest first; it is not among them. Stops at a cycle
    /// or an unknown id, which [`Net::validate`] refuses.
    #[must_use]
    pub fn ancestors(&self, object: ObjectId) -> Vec<ObjectId> {
        let mut found = Vec::new();
        let mut at = self.objects.get(object.0 as usize).and_then(|o| o.parent);
        while let Some(o) = at {
            if o == object || found.contains(&o) || o.0 as usize >= self.objects.len() {
                break;
            }
            found.push(o);
            at = self.objects[o.0 as usize].parent;
        }
        found
    }

    /// Whether `inner` is `outer` or lies inside it at any depth.
    #[must_use]
    pub fn within(&self, inner: ObjectId, outer: ObjectId) -> bool {
        inner == outer || self.ancestors(inner).contains(&outer)
    }

    /// The objects directly inside `object`; with `None`, those at the top level.
    #[must_use]
    pub fn children(&self, object: Option<ObjectId>) -> Vec<ObjectId> {
        (0..self.objects.len())
            .filter(|&i| self.objects[i].parent == object)
            .map(|i| ObjectId(index(i)))
            .collect()
    }

    /// The object's name with the names of the objects around it, outermost first, joined by
    /// dots: `Bank.Cashier 3`.
    #[must_use]
    pub fn object_path(&self, object: ObjectId) -> String {
        self.path_of(object, |o| o.name.clone())
    }

    /// Like [`Net::object_path`], with the counts of the objects: `Bank ×2.Cashier ×3`.
    #[must_use]
    pub fn object_label(&self, object: ObjectId) -> String {
        self.path_of(object, PetriObject::label)
    }

    fn path_of(&self, object: ObjectId, name: impl Fn(&PetriObject) -> String) -> String {
        let mut names: Vec<String> = (self.ancestors(object).iter().rev())
            .chain(std::iter::once(&object))
            .filter_map(|o| self.objects.get(o.0 as usize))
            .map(name)
            .collect();
        if names.len() == 1 {
            return names.remove(0);
        }
        names.join(".")
    }

    /// The template named `name`.
    #[must_use]
    pub fn template(&self, name: &str) -> Option<&Template> {
        self.templates.iter().find(|t| t.name == name)
    }

    /// The place whose tokens `place` uses: the place itself, or the one a reference place
    /// stands for.
    #[must_use]
    pub fn resolve(&self, place: PlaceId) -> PlaceId {
        self.places
            .get(place.0 as usize)
            .and_then(|p| p.reference)
            .unwrap_or(place)
    }

    /// The place the line of reference place `place` goes to: the one chosen
    /// ([`LinkLine::to`]) if it stands for the same place and the lines from it lead on to that
    /// place, else the place itself. `None` for a place of its own.
    #[must_use]
    pub fn link_end(&self, place: PlaceId) -> Option<PlaceId> {
        let first = self.places.get(place.0 as usize)?;
        let target = first.reference?;
        let Some(chosen) = first.line.to else {
            return Some(target);
        };
        let alike = |p: PlaceId| (p.0 as usize) < self.places.len() && self.resolve(p) == target;
        let mut at = chosen;
        for _ in 0..self.places.len() {
            if at == target {
                return Some(chosen);
            }
            if at == place || !alike(at) {
                break;
            }
            // A line to a place that no longer fits goes to the place itself.
            at = self.places[at.0 as usize]
                .line
                .to
                .filter(|&next| alike(next))
                .unwrap_or(target);
        }
        Some(target)
    }

    /// Draws the link between `a` and `b`, which stand for the same place, as a line from one to
    /// the other, instead of the line `a` (or, where that would cut both off, `b`) had. Returns
    /// the reference place whose line changed, or `None` if they are joined by a line already or
    /// are not the same place.
    pub fn draw_link(&mut self, a: PlaceId, b: PlaceId) -> Option<PlaceId> {
        let target = self.resolve(a);
        if a == b || self.resolve(b) != target {
            return None;
        }
        if self.link_end(a) == Some(b) || self.link_end(b) == Some(a) {
            return None;
        }
        // Whether the lines from `b` lead through `a`.
        let mut at = b;
        let mut through = a == target;
        for _ in 0..self.places.len() {
            match self.link_end(at) {
                Some(next) if !through => {
                    through = next == a;
                    at = next;
                }
                _ => break,
            }
        }
        let (reference, to) = if through { (b, a) } else { (a, b) };
        let place = self.places.get_mut(reference.0 as usize)?;
        place.line = place.line.redrawn((to != target).then_some(to));
        Some(reference)
    }

    /// The priority of the object `t` belongs to; 0 outside objects.
    #[must_use]
    pub fn object_priority(&self, t: TransitionId) -> i64 {
        self.transitions
            .get(t.0 as usize)
            .and_then(|t| t.object)
            .and_then(|o| self.objects.get(o.0 as usize))
            .map_or(0, |o| o.priority)
    }

    /// The name of a place as shown: a reference place has a name of its own, or, without one,
    /// the name of the place it stands for.
    #[must_use]
    pub fn place_name(&self, place: PlaceId) -> &str {
        match self.places.get(place.0 as usize) {
            Some(p) if p.reference.is_some() && !p.name.trim().is_empty() => p.name.as_str(),
            _ => self
                .places
                .get(self.resolve(place).0 as usize)
                .map_or("", |p| p.name.as_str()),
        }
    }

    /// The colours a place is drawn in: its own, and where a reference place has none, those of
    /// the place it stands for.
    #[must_use]
    pub fn place_color(&self, place: PlaceId) -> NodeColors {
        let of =
            |p: PlaceId| (self.places.get(p.0 as usize)).map_or(NodeColors::default(), |p| p.color);
        of(place).or(of(self.resolve(place)))
    }

    /// `Object.Name` for a transition in an object, else its name.
    #[must_use]
    pub fn qualified_transition_name(&self, t: TransitionId) -> String {
        let Some(tr) = self.transitions.get(t.0 as usize) else {
            return String::new();
        };
        match tr.object.filter(|o| (o.0 as usize) < self.objects.len()) {
            Some(object) => format!("{}.{}", self.object_path(object), tr.name),
            None => tr.name.clone(),
        }
    }

    /// `Object.Name` for a place in an object, else its name. A reference place is named after
    /// the place it stands for.
    #[must_use]
    pub fn qualified_place_name(&self, place: PlaceId) -> String {
        let place = self.resolve(place);
        let Some(p) = self.places.get(place.0 as usize) else {
            return String::new();
        };
        match p.object.filter(|o| (o.0 as usize) < self.objects.len()) {
            Some(object) => format!("{}.{}", self.object_path(object), p.name),
            None => p.name.clone(),
        }
    }

    /// The transition with this id.
    ///
    /// # Errors
    /// [`Error::UnknownTransition`] if there is none.
    pub fn transition(&self, id: TransitionId) -> Result<&Transition, Error> {
        self.transitions
            .get(id.0 as usize)
            .ok_or(Error::UnknownTransition(id))
    }

    /// The input arcs of `t`, in the order of the net.
    pub fn inputs(&self, t: TransitionId) -> impl Iterator<Item = &Arc> {
        self.arcs
            .iter()
            .filter(move |a| a.transition == t && a.direction == Direction::Input)
    }

    /// The output arcs of `t`, in the order of the net.
    pub fn outputs(&self, t: TransitionId) -> impl Iterator<Item = &Arc> {
        self.arcs
            .iter()
            .filter(move |a| a.transition == t && a.direction == Direction::Output)
    }
}

pub(crate) fn index(i: usize) -> u32 {
    u32::try_from(i).expect("more than u32::MAX nodes in a net")
}
