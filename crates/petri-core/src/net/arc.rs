//! Arcs.

use super::colours::ArcColours;
use super::node::{PlaceId, TransitionId};
use super::view::View;
use crate::Rgb;
use serde::{Deserialize, Serialize};

/// Which way an arc points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// Place → transition.
    Input,
    /// Transition → place.
    Output,
}

/// Where the line of an arc meets its nodes: the points chosen on their edges, each as a step from
/// the middle of its node; the program chooses where there is none. The firing rules do not use
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ArcEnds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<[f32; 2]>,
    /// Whether the line, which got bends or ends of its own, was one of several side by side: the
    /// others stay where they were beside it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub beside: bool,
}

impl ArcEnds {
    /// Whether there is nothing to keep.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the user has chosen one of the points.
    #[must_use]
    pub fn chosen(&self) -> bool {
        self.place.is_some() || self.transition.is_some()
    }

    /// Those of the arc with its nodes turned or mirrored by `turn`.
    #[must_use]
    pub fn map(&self, turn: impl Fn([f32; 2]) -> [f32; 2]) -> Self {
        Self {
            place: self.place.map(&turn),
            transition: self.transition.map(&turn),
            beside: self.beside,
        }
    }
}

/// The points an arc's line bends at, from its source on, each as a step from its transition: so
/// they go along with it wherever its object is drawn. The firing rules do not use them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ArcBends {
    /// In the views of the objects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<[f32; 2]>,
    /// In the view of the net; as in those of the objects if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<Vec<[f32; 2]>>,
    /// Where it meets its nodes in the views of the objects.
    #[serde(default, skip_serializing_if = "ArcEnds::is_empty")]
    pub objects_ends: ArcEnds,
    /// The same in the view of the net; as in those of the objects if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_ends: Option<ArcEnds>,
    /// How the copies of the arc of an object ×N are drawn in the view of the net, by the number
    /// of the copy; `None` for one drawn as the arc.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<Option<ArcLook>>,
}

/// How one copy of an arc is drawn in the view of the net. The firing rules do not use it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ArcLook {
    /// The points its line bends at, as steps from its transition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<[f32; 2]>,
    #[serde(default, skip_serializing_if = "ArcEnds::is_empty")]
    pub ends: ArcEnds,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
    #[serde(default, skip_serializing_if = "is_middle_layer")]
    pub order: i32,
}

impl ArcBends {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    #[must_use]
    pub fn get(&self, view: View) -> &[[f32; 2]] {
        match (view, &self.net) {
            (View::Net, Some(net)) => net,
            _ => &self.objects,
        }
    }

    /// Those of `view`, to change: the view of the net gets its own.
    pub fn get_mut(&mut self, view: View) -> &mut Vec<[f32; 2]> {
        match view {
            View::Net => self.net.get_or_insert_with(|| self.objects.clone()),
            View::Objects | View::Folded => &mut self.objects,
        }
    }

    #[must_use]
    pub fn ends(&self, view: View) -> ArcEnds {
        match (view, self.net_ends) {
            (View::Net, Some(net)) => net,
            _ => self.objects_ends,
        }
    }

    /// Those of `view`, to change: the view of the net gets its own.
    pub fn ends_mut(&mut self, view: View) -> &mut ArcEnds {
        match view {
            View::Net => self.net_ends.get_or_insert(self.objects_ends),
            View::Objects | View::Folded => &mut self.objects_ends,
        }
    }

    /// Whether the line has a way of its own in `view`.
    #[must_use]
    pub fn is_drawn(&self, view: View) -> bool {
        !self.get(view).is_empty() || self.ends(view).chosen()
    }

    /// Leaves the way of the line in `view` to the program.
    pub fn clear(&mut self, view: View) {
        self.get_mut(view).clear();
        *self.ends_mut(view) = ArcEnds::default();
    }

    /// Turns their order around, for the arc turned around.
    pub fn reverse(&mut self) {
        self.objects.reverse();
        if let Some(net) = &mut self.net {
            net.reverse();
        }
        for copy in self.copies.iter_mut().flatten() {
            copy.bends.reverse();
        }
    }
}

/// An arc between a place and a transition. Its meaning is given by `kind`, an id in an
/// [`ArcKindRegistry`](crate::ArcKindRegistry).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arc {
    pub place: PlaceId,
    pub transition: TransitionId,
    pub direction: Direction,
    /// Tokens needed or taken; for a dynamic-priority arc, the factor (may be negative).
    pub weight: i64,
    pub kind: String,
    /// Which tokens it is about, if not only plain ones.
    #[serde(default, skip_serializing_if = "ArcColours::is_empty")]
    pub colours: ArcColours,
    /// Of an output arc to a place whose tokens have numbers: where the number is from; none for
    /// that of the token taken (see [`Net::number_sources`](crate::Net::number_sources)), or 0
    /// if that has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<super::numbers::NumberSource>,
    /// The symbol its weight is bound to (see [`Net::apply_symbols`](crate::Net::apply_symbols)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_symbol: Option<String>,
    /// The points its line bends at.
    #[serde(default, skip_serializing_if = "ArcBends::is_empty")]
    pub bends: ArcBends,
    /// The colour it is drawn in; the drawing's own if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
    /// Which arcs it is drawn over: those of a lower order, and those before it of the same one.
    #[serde(default, skip_serializing_if = "is_middle_layer")]
    pub order: i32,
}

/// The kind of an arc of a net written out by colours that takes from the place of all colours
/// together as many tokens as the arc before it took from the place of one.
pub(super) const SAME: &str = "as the one before";

impl Arc {
    /// Whether it takes tokens when its transition fires, and not only reads the place.
    #[must_use]
    pub fn takes_tokens(&self) -> bool {
        self.direction == Direction::Input && (self.kind == "standard" || self.is_all())
    }

    /// Whether it takes all tokens of its place, or puts as many as were taken so.
    #[must_use]
    pub fn is_all(&self) -> bool {
        self.kind == crate::All::ID
    }

    /// How many tokens an output arc puts, if `all` tokens were taken by the arcs that take all.
    #[must_use]
    pub fn puts(&self, all: u64) -> u64 {
        let weight = u64::try_from(self.weight).unwrap_or(0);
        if self.is_all() {
            weight.saturating_mul(all)
        } else {
            weight
        }
    }

    /// Its weight: that of the plain tokens or of those of any colour, or if it is about tokens of
    /// one colour only, theirs.
    pub fn only_weight(&mut self) -> &mut i64 {
        if self.weight == 0
            && let Some(weight) = self.colours.of.values_mut().next()
        {
            return weight;
        }
        &mut self.weight
    }

    /// Makes its weights ones of a kind that counts tokens: positive.
    pub fn make_positive(&mut self) {
        for weight in self.colours.of.values_mut() {
            *weight = weight.saturating_abs().max(1);
        }
        let least = i64::from(self.colours.any || self.colours.of.is_empty());
        self.weight = self.weight.saturating_abs().max(least);
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference
fn is_middle_layer(order: &i32) -> bool {
    *order == 0
}
