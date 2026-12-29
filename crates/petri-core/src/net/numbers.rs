//! Tokens with a number: the length of a message, the priority of an order.

use super::Net;
use super::arc::{Arc, Direction};
use super::node::{Delay, PlaceId, Transition, TransitionId};
use serde::{Deserialize, Serialize};

/// Which token of a place is taken first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TakenFirst {
    /// The one that came first.
    #[default]
    Arrival,
    /// The one with the smallest number; of equal ones, the one that came first.
    Smallest,
    /// The one with the largest number.
    Largest,
}

/// What a place whose tokens have a number each knows of them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Numbers {
    #[serde(default)]
    pub first: TakenFirst,
    /// The numbers of the tokens it starts with, the plain ones and then those of each colour;
    /// 0 for those past the end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub initial: Vec<f64>,
}

/// Where the number of a token that an output arc puts comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NumberSource {
    /// From the token taken from this input place (or a reference to it).
    Of(PlaceId),
    /// A new one by this law, for each token.
    Law(Delay),
}

/// What the number of a token adds to the delay of the transition that takes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerUnit {
    /// How long each unit of the number takes.
    pub factor: f64,
    /// The input place whose token counts; none for the first one with numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<PlaceId>,
}

impl Arc {
    /// Changes the place its number is from as `place` says; `None` for the usual one.
    pub fn move_number_source(&mut self, place: &dyn Fn(PlaceId) -> Option<PlaceId>) {
        if let Some(NumberSource::Of(p)) = self.number {
            self.number = place(p).map(NumberSource::Of);
        }
    }
}

impl Transition {
    /// The same for the number that its delay goes by.
    pub fn move_number_source(&mut self, place: &dyn Fn(PlaceId) -> Option<PlaceId>) {
        if let Some(per_unit) = &mut self.per_unit {
            per_unit.of = per_unit.of.and_then(place);
        }
    }
}

impl Net {
    /// Whether the tokens of some place have numbers.
    #[must_use]
    pub fn has_numbers(&self) -> bool {
        self.places.iter().any(|p| p.numbers.is_some())
    }

    /// The places (not references to them) from which `t` takes tokens with numbers, in the
    /// order of its arcs: the token of the first one gives its number unless another is chosen.
    #[must_use]
    pub fn number_sources(&self, t: TransitionId) -> Vec<PlaceId> {
        let mut found = Vec::new();
        for arc in &self.arcs {
            if arc.transition != t || arc.direction != Direction::Input || !arc.takes_tokens() {
                continue;
            }
            let place = self.resolve(arc.place);
            let numbered = (self.places.get(place.0 as usize)).is_some_and(|p| p.numbers.is_some());
            if numbered && !found.contains(&place) {
                found.push(place);
            }
        }
        found
    }

    /// The one of [`Net::number_sources`] that counts if `wanted` is chosen: the first one if it
    /// is not among them.
    #[must_use]
    pub fn number_source(&self, t: TransitionId, wanted: Option<PlaceId>) -> Option<PlaceId> {
        let sources = self.number_sources(t);
        (wanted.map(|p| self.resolve(p)))
            .filter(|p| sources.contains(p))
            .or_else(|| sources.first().copied())
    }

    /// Changes the places that numbers are from as `place` says, everywhere.
    pub fn move_number_sources(&mut self, place: &dyn Fn(PlaceId) -> Option<PlaceId>) {
        for arc in &mut self.arcs {
            arc.move_number_source(place);
        }
        for transition in &mut self.transitions {
            transition.move_number_source(place);
        }
    }
}
