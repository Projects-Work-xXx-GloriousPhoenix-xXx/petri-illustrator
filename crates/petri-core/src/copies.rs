//! What the copies of a counted object (see [`PetriObject::count`]) have of their own: values of
//! its template's parameters ([`PetriObject::copies`]) and the places its references stand for
//! ([`Place::copy_references`]). In all else the copies are alike.

use crate::{
    Arc, Net, ObjectId, Parameter, ParameterTarget, ParameterValue, Place, PlaceId, Transition,
    TransitionId,
};
#[allow(unused_imports)] // for the links in the docs
use crate::{Error, PetriObject};

fn id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// The element of a net a parameter of an instance sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Element {
    Place(PlaceId),
    Transition(TransitionId),
    /// An arc, by its index.
    Arc(usize),
}

/// The values the copies of a counted object have for one field, by copy; `None` for a copy that
/// has the object's own.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyValues<'a> {
    pub object: ObjectId,
    pub element: Element,
    pub values: Vec<Option<&'a ParameterValue>>,
}

impl ParameterValue {
    /// Sets the field of `place` this is a value of.
    pub fn set_place(&self, place: &mut Place) {
        if let Self::Tokens(n) = self {
            place.initial_tokens = *n;
        }
    }

    /// Sets the field `target` of `transition`; a value of another kind changes nothing.
    pub fn set_transition(&self, target: ParameterTarget, transition: &mut Transition) {
        match (target, self) {
            (ParameterTarget::Delay { .. }, Self::Delay(d)) => transition.delay = d.clone(),
            (ParameterTarget::Priority { .. }, Self::Number(n)) => transition.priority = *n,
            (ParameterTarget::Channels { .. }, Self::Channels(c)) => transition.channels = *c,
            (ParameterTarget::Probability { .. }, Self::Probability(p)) => {
                transition.probability = *p;
            }
            _ => {}
        }
    }

    /// Sets the weight of `arc`.
    pub fn set_arc(&self, arc: &mut Arc) {
        if let Self::Number(n) = self {
            arc.weight = *n;
        }
    }
}

impl Net {
    /// The elements of `instance`, an instance of a template with `parameter`, that it sets.
    #[must_use]
    pub fn parameter_elements(&self, instance: ObjectId, parameter: &Parameter) -> Vec<Element> {
        // The instance's own nodes, or those of the objects in it with the parameter's roles.
        let homes: Vec<ObjectId> = if parameter.objects.is_empty() {
            vec![instance]
        } else {
            (0..self.objects.len())
                .map(|i| ObjectId(id(i)))
                .filter(|&o| {
                    o != instance
                        && (self.objects[o.0 as usize].role)
                            .is_some_and(|r| parameter.objects.contains(&r))
                        && self.within(o, instance)
                })
                .collect()
        };
        let place = |home: ObjectId, role: u32| {
            (self.places.iter())
                .position(|p| p.object == Some(home) && p.role == Some(role))
                .map(|i| PlaceId(id(i)))
        };
        let transition = |home: ObjectId, role: u32| {
            (self.transitions.iter())
                .position(|t| t.object == Some(home) && t.role == Some(role))
                .map(|i| TransitionId(id(i)))
        };
        homes
            .into_iter()
            .filter_map(|home| match parameter.target {
                ParameterTarget::Delay { transition: t }
                | ParameterTarget::Priority { transition: t }
                | ParameterTarget::Channels { transition: t }
                | ParameterTarget::Probability { transition: t } => {
                    transition(home, t).map(Element::Transition)
                }
                ParameterTarget::Tokens { place: p } => place(home, p).map(Element::Place),
                ParameterTarget::Weight {
                    place: p,
                    transition: t,
                    direction,
                } => {
                    let (p, t) = (place(home, p)?, transition(home, t)?);
                    (self.arcs.iter())
                        .position(|a| a.place == p && a.transition == t && a.direction == direction)
                        .map(Element::Arc)
                }
            })
            .collect()
    }

    /// The values the copies of `object` have of their own, with the parameter each is of.
    #[must_use]
    pub fn copy_values(&self, object: ObjectId) -> Vec<(&Parameter, CopyValues<'_>)> {
        let Some(o) = self.objects.get(object.0 as usize) else {
            return Vec::new();
        };
        let copies = &o.copies[..o.copies.len().min(o.count as usize)];
        if o.count < 2 || copies.iter().all(|c| c.is_empty()) {
            return Vec::new();
        }
        let Some(template) = o.template.as_deref().and_then(|name| self.template(name)) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for parameter in &template.parameters {
            let values: Vec<_> = copies.iter().map(|c| c.get(&parameter.name)).collect();
            if values.iter().all(Option::is_none) {
                continue;
            }
            for element in self.parameter_elements(object, parameter) {
                // A place that is one for all the copies has nothing to differ in.
                if let Element::Place(p) = element
                    && self.places[p.0 as usize].shared
                    && self.counted_around(self.places[p.0 as usize].object) == Some(object)
                {
                    continue;
                }
                let values = values.clone();
                found.push((
                    parameter,
                    CopyValues {
                        object,
                        element,
                        values,
                    },
                ));
            }
        }
        found
    }

    /// The innermost counted object around something in `object`, itself included.
    #[must_use]
    pub fn counted_around(&self, object: Option<ObjectId>) -> Option<ObjectId> {
        let object = object?;
        std::iter::once(object)
            .chain(self.ancestors(object))
            .find(|o| self.objects.get(o.0 as usize).is_some_and(|o| o.count > 1))
    }

    /// The place reference place `place` stands for in one copy; `copy` gives the number, from
    /// 0, of the copy of a counted object it is in. A place of [`Place::copy_references`] that
    /// cannot stand there (a place inside the counted object itself, say) is passed over.
    #[must_use]
    pub fn resolve_in(&self, place: PlaceId, copy: impl Fn(ObjectId) -> Option<usize>) -> PlaceId {
        let mut at = place;
        // References may lead to an input of a template's instance, a reference itself.
        for _ in 0..self.places.len() {
            let Some(p) = self.places.get(at.0 as usize) else {
                break;
            };
            let Some(usual) = p.reference else {
                break;
            };
            let own = (!p.copy_references.is_empty())
                .then(|| self.counted_around(p.object))
                .flatten()
                .and_then(|object| self.copy_reference(at, object, copy(object)?));
            at = own.unwrap_or(usual);
        }
        at
    }

    /// The place `place` stands for in copy `k` of `object`, the counted object around it, if
    /// that copy has one of its own.
    fn copy_reference(&self, place: PlaceId, object: ObjectId, k: usize) -> Option<PlaceId> {
        let chosen = (*self.places[place.0 as usize].copy_references.get(k)?)?;
        let target = self.resolve(chosen);
        let home = self.places.get(target.0 as usize)?.object;
        (target != place && !home.is_some_and(|o| self.within(o, object))).then_some(target)
    }

    /// The counted object whose next copy has the place that reference place `place` stands for
    /// (see [`Place::next_copy`]); `None` if it stands for one in its own copy, or outside.
    #[must_use]
    pub fn next_copy_of(&self, place: PlaceId) -> Option<ObjectId> {
        let p = (self.places.get(place.0 as usize)).filter(|p| p.next_copy)?;
        self.next_copy_between(place, p.reference?)
    }

    /// The reference places by which the copies of `object` follow each other in a ring.
    pub fn ring_places(&self, object: ObjectId) -> impl Iterator<Item = PlaceId> + '_ {
        (0..self.places.len())
            .map(|i| PlaceId(id(i)))
            .filter(move |&p| self.next_copy_of(p) == Some(object))
    }

    /// The counted object in whose next copy reference place `place` could stand for `target`:
    /// the innermost one around both.
    #[must_use]
    pub fn next_copy_between(&self, place: PlaceId, target: PlaceId) -> Option<ObjectId> {
        let object = |p: PlaceId| self.counted_around(self.places.get(p.0 as usize)?.object);
        let around = object(place)?;
        let real = self.places[target.0 as usize].reference.is_none();
        (place != target && real && object(target) == Some(around)).then_some(around)
    }

    /// The other places reference place `place` stands for in some copies of the counted object
    /// around it, besides the one it stands for in the rest; each once.
    #[must_use]
    pub fn other_references(&self, place: PlaceId) -> Vec<PlaceId> {
        let mut found = Vec::new();
        let Some(p) = self.places.get(place.0 as usize) else {
            return found;
        };
        if p.reference.is_none() || p.copy_references.is_empty() {
            return found;
        }
        let Some(object) = self.counted_around(p.object) else {
            return found;
        };
        let usual = self.resolve(place);
        for k in 0..(self.objects[object.0 as usize].count as usize).min(p.copy_references.len()) {
            if let Some(target) = self.copy_reference(place, object, k)
                && target != usual
                && !found.contains(&target)
            {
                found.push(target);
            }
        }
        found
    }

    /// Whether the copies of `object` differ from each other.
    #[must_use]
    pub fn copies_differ(&self, object: ObjectId) -> bool {
        self.objects
            .get(object.0 as usize)
            .is_some_and(|o| o.count > 1)
            && (!self.copy_values(object).is_empty()
                || (0..self.places.len()).any(|i| {
                    !self.places[i].copy_references.is_empty()
                        && self.counted_around(self.places[i].object) == Some(object)
                        && !self.other_references(PlaceId(id(i))).is_empty()
                }))
    }
}
