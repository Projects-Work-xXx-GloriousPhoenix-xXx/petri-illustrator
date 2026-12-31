//! Adding and removing nodes, objects and arcs.

use super::arc::{Arc, ArcBends, Direction};
use super::colours::ArcColours;
use super::node::{Delay, Place, PlaceId, Transition, TransitionId};
use super::object::{ObjectId, PetriObject};
use super::view::{LabelPosition, Layouts, LinkLine, NodeColors, Orientation};
use super::{Net, index};
use crate::{Error, TransitionSymbols};
use std::collections::BTreeMap;

impl Net {
    /// Adds a place and returns its id.
    pub fn add_place(&mut self, name: impl Into<String>, initial_tokens: u64) -> PlaceId {
        self.places.push(Place {
            name: name.into(),
            initial_tokens,
            coloured: BTreeMap::new(),
            numbers: None,
            position: [0.0; 2],
            layouts: Layouts::default(),
            label: LabelPosition::Auto,
            object: None,
            reference: None,
            copy_references: Vec::new(),
            next_copy: false,
            shared: false,
            line: LinkLine::default(),
            color: NodeColors::default(),
            role: None,
            tokens_symbol: None,
        });
        PlaceId(index(self.places.len() - 1))
    }

    /// Adds a transition and returns its id.
    pub fn add_transition(&mut self, name: impl Into<String>, priority: i64) -> TransitionId {
        self.transitions.push(Transition {
            name: name.into(),
            priority,
            position: [0.0; 2],
            layouts: Layouts::default(),
            label: LabelPosition::Auto,
            orientation: Orientation::Vertical,
            color: NodeColors::default(),
            delay: Delay::default(),
            per_unit: None,
            by_colour: BTreeMap::new(),
            channels: None,
            object: None,
            role: None,
            probability: 1.0,
            symbols: TransitionSymbols::default(),
        });
        TransitionId(index(self.transitions.len() - 1))
    }

    /// Removes a place with its arcs, and the reference places that stand for it. Places after
    /// a removed one move down by one id.
    ///
    /// # Errors
    /// [`Error::UnknownPlace`] if there is none.
    pub fn remove_place(&mut self, id: PlaceId) -> Result<Place, Error> {
        let place = self
            .places
            .get(id.0 as usize)
            .cloned()
            .ok_or(Error::UnknownPlace(id))?;
        self.remove_places(&[id]);
        Ok(place)
    }

    /// Removes the places `ids` (unknown ones are skipped) with their arcs, and the reference
    /// places that stand for any of them.
    pub fn remove_places(&mut self, ids: &[PlaceId]) {
        let doomed = |p: &Place, i: usize| {
            let id = PlaceId(index(i));
            ids.contains(&id) || p.reference.is_some_and(|r| ids.contains(&r))
        };
        let mut all: Vec<PlaceId> = self
            .places
            .iter()
            .enumerate()
            .filter(|(i, p)| doomed(p, *i))
            .map(|(i, _)| PlaceId(index(i)))
            .collect();
        all.sort_unstable_by(|a, b| b.cmp(a));
        for id in all {
            self.remove_one_place(id);
        }
    }

    fn remove_one_place(&mut self, id: PlaceId) -> Place {
        self.arcs.retain(|a| a.place != id);
        for arc in &mut self.arcs {
            if arc.place > id {
                arc.place.0 -= 1;
            }
        }
        for place in &mut self.places {
            match &mut place.reference {
                Some(r) if *r == id => place.reference = None,
                Some(r) if *r > id => r.0 -= 1,
                _ => {}
            }
            for own in &mut place.copy_references {
                match own {
                    Some(r) if *r == id => *own = None,
                    Some(r) if *r > id => r.0 -= 1,
                    _ => {}
                }
            }
            match &mut place.line.to {
                Some(r) if *r == id => place.line = LinkLine::default(),
                Some(r) if *r > id => r.0 -= 1,
                _ => {}
            }
        }
        self.stop_when.place_removed(id);
        let moved = |p: PlaceId| match p.cmp(&id) {
            std::cmp::Ordering::Less => Some(p),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(PlaceId(p.0 - 1)),
        };
        self.token_times = (self.token_times.iter())
            .filter_map(|time| time.moved(&moved))
            .collect();
        self.move_crossings(&moved, &Some);
        self.move_number_sources(&moved);
        self.places.remove(id.0 as usize)
    }

    /// Adds a Petri object and returns its id.
    pub fn add_object(&mut self, name: impl Into<String>, priority: i64) -> ObjectId {
        self.objects.push(PetriObject {
            name: name.into(),
            priority,
            count: 1,
            count_symbol: None,
            parent: None,
            role: None,
            collapsed: false,
            template: None,
            values: BTreeMap::new(),
            copies: Vec::new(),
            copy_symbols: Vec::new(),
            rotation: 0.0,
            folded_offset: None,
            folded_size: None,
        });
        ObjectId(index(self.objects.len() - 1))
    }

    /// Removes a Petri object. Its places, transitions and the objects inside it stay, now in
    /// the object around it (or at the top level). Objects after it move down by one id.
    ///
    /// # Errors
    /// [`Error::UnknownObject`] if there is none.
    pub fn remove_object(&mut self, id: ObjectId) -> Result<PetriObject, Error> {
        let Some(parent) = self.objects.get(id.0 as usize).map(|o| o.parent) else {
            return Err(Error::UnknownObject(id));
        };
        let shift = |object: &mut Option<ObjectId>| {
            if *object == Some(id) {
                *object = parent;
            }
            if let Some(o) = object
                && *o > id
            {
                o.0 -= 1;
            }
        };
        self.places.iter_mut().for_each(|p| shift(&mut p.object));
        self.transitions
            .iter_mut()
            .for_each(|t| shift(&mut t.object));
        self.objects.iter_mut().for_each(|o| shift(&mut o.parent));
        Ok(self.objects.remove(id.0 as usize))
    }

    /// Removes a transition with its arcs. Transitions after it move down by one id.
    ///
    /// # Errors
    /// [`Error::UnknownTransition`] if there is none.
    pub fn remove_transition(&mut self, id: TransitionId) -> Result<Transition, Error> {
        self.transition(id)?;
        self.arcs.retain(|a| a.transition != id);
        for arc in &mut self.arcs {
            if arc.transition > id {
                arc.transition.0 -= 1;
            }
        }
        self.stop_when.transition_removed(id);
        self.move_crossings(&Some, &|t| match t.cmp(&id) {
            std::cmp::Ordering::Less => Some(t),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(TransitionId(t.0 - 1)),
        });
        Ok(self.transitions.remove(id.0 as usize))
    }

    /// Adds an input arc (place → transition) of the given kind.
    pub fn add_input(&mut self, place: PlaceId, transition: TransitionId, weight: i64, kind: &str) {
        self.arcs.push(Arc {
            place,
            transition,
            direction: Direction::Input,
            weight,
            kind: kind.to_owned(),
            colours: ArcColours::default(),
            number: None,
            weight_symbol: None,
            bends: ArcBends::default(),
            color: None,
            order: 0,
        });
    }

    /// Adds an output arc (transition → place).
    pub fn add_output(&mut self, transition: TransitionId, place: PlaceId, weight: i64) {
        self.arcs.push(Arc {
            place,
            transition,
            direction: Direction::Output,
            weight,
            kind: "standard".to_owned(),
            colours: ArcColours::default(),
            number: None,
            weight_symbol: None,
            bends: ArcBends::default(),
            color: None,
            order: 0,
        });
    }
}
