//! Places and transitions.

use super::colours::ColourValues;
use super::numbers::{Numbers, PerUnit};
use super::object::ObjectId;
use super::view::{LabelPosition, Layouts, LinkLine, NodeColors, Orientation, View};
use crate::TransitionSymbols;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Index of a place in its [`Net`](crate::Net).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PlaceId(pub u32);

/// Index of a transition in its [`Net`](crate::Net).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TransitionId(pub u32);

/// A place and its initial number of tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub initial_tokens: u64,
    /// Its tokens of each colour, by name; `initial_tokens` are the plain ones.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub coloured: BTreeMap<String, u64>,
    /// If its tokens have a number each, what is known of them. Not for a reference place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbers: Option<Numbers>,
    /// Where the place is drawn (centre, in diagram units) in the view shown. Not used by the
    /// firing rules.
    #[serde(default)]
    pub position: [f32; 2],
    /// Where it is drawn in the other views.
    #[serde(default, skip_serializing_if = "Layouts::is_empty")]
    pub layouts: Layouts,
    /// Where its name is drawn.
    #[serde(default)]
    pub label: LabelPosition,
    /// The Petri object it belongs to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<ObjectId>,
    /// For a reference place: the place it stands for. It shares that place's tokens (its own
    /// initial tokens are not used). Its own name, when not empty, is what it is called in its
    /// object; empty, it is called as the place it stands for. Lets an object use a place of
    /// another object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<PlaceId>,
    /// For a reference place in a counted object: the places it stands for in the copies of the
    /// innermost one around it, by copy; `None`, or no entry, for a copy where it stands for
    /// `reference`. See [`Net::resolve_in`](crate::Net::resolve_in).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copy_references: Vec<Option<PlaceId>>,
    /// For a reference place in a counted object that stands for a place of that object: whether
    /// it is the one in the next copy, after the last one the first. So the copies follow each
    /// other in a ring; a copy with an entry in `copy_references` leads out of it. See
    /// [`Net::next_copy_of`](crate::Net::next_copy_of).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub next_copy: bool,
    /// For a place of its own in a counted object: whether it is one for all the copies of the
    /// innermost one around it, as a place shared with other objects is, and not one in each.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// For a reference place: how its link is drawn.
    #[serde(default, skip_serializing_if = "LinkLine::is_empty")]
    pub line: LinkLine,
    /// Its colours in the drawing, in every view. The firing rules do not use them.
    #[serde(default, skip_serializing_if = "NodeColors::is_empty")]
    pub color: NodeColors,
    /// In an instance of a template: which node of the template this is. Nodes with the same
    /// role, in objects with the same role (see [`PetriObject::role`](crate::PetriObject::role)), in instances of one
    /// template correspond.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<u32>,
    /// The symbol its initial tokens are bound to (see [`Net::apply_symbols`](crate::Net::apply_symbols)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_symbol: Option<String>,
}

/// How long a transition takes to fire, in model time. Used by the timed simulation; the token
/// game ignores it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "law", rename_all = "kebab-case")]
pub enum Delay {
    /// Always `value`.
    Constant { value: f64 },
    /// Uniform on `mean ± spread`.
    Uniform { mean: f64, spread: f64 },
    /// Exponential with this mean.
    Exponential { mean: f64 },
    /// Normal (Gaussian) with this mean and standard deviation; negative samples count as 0.
    Normal { mean: f64, deviation: f64 },
    /// Erlang: the sum of `shape` exponential phases, with this mean in all. Shape 1 is the
    /// exponential law; a larger shape is less spread (coefficient of variation 1/√shape).
    Erlang { mean: f64, shape: u32 },
    /// Empirical: the distribution function given by points (value, cumulative probability),
    /// linear between them. Values and probabilities do not decrease; the probabilities go from
    /// 0 to 1.
    Empirical { points: Vec<[f64; 2]> },
}

impl Default for Delay {
    fn default() -> Self {
        Self::Constant { value: 0.0 }
    }
}

impl Delay {
    /// A sample, drawing numbers uniform on `[0, 1)` from `unit`; never negative.
    #[must_use]
    pub fn sample(&self, unit: &mut impl FnMut() -> f64) -> f64 {
        let value = match self {
            Self::Constant { value } => *value,
            Self::Uniform { mean, spread } => mean - spread + 2.0 * spread * unit(),
            Self::Exponential { mean } => -mean * (1.0 - unit()).ln(),
            Self::Normal { mean, deviation } => {
                // Box–Muller.
                let (u, v) = (1.0 - unit(), unit());
                mean + deviation * (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
            }
            Self::Erlang { mean, shape } => {
                let phase = mean / f64::from((*shape).max(1));
                (0..(*shape).max(1))
                    .map(|_| -phase * (1.0 - unit()).ln())
                    .sum()
            }
            Self::Empirical { points } => empirical_quantile(points, unit()),
        };
        value.max(0.0)
    }

    /// Whether the law is well formed: every number finite and not negative, a shape from 1,
    /// and the points of an empirical law in order from probability 0 to 1.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let ok = |x: f64| x.is_finite() && x >= 0.0;
        match self {
            Self::Constant { value } => ok(*value),
            Self::Uniform { mean, spread } => ok(*mean) && ok(*spread),
            Self::Exponential { mean } => ok(*mean),
            Self::Normal { mean, deviation } => ok(*mean) && ok(*deviation),
            Self::Erlang { mean, shape } => ok(*mean) && *shape >= 1,
            Self::Empirical { points } => {
                points.len() >= 2
                    && points.iter().all(|&[x, p]| ok(x) && ok(p) && p <= 1.0)
                    && points
                        .windows(2)
                        .all(|w| w[0][0] <= w[1][0] && w[0][1] <= w[1][1])
                    && points.first().is_some_and(|p| p[1] == 0.0)
                    && points.last().is_some_and(|p| p[1] == 1.0)
            }
        }
    }

    /// The mean of the law (of a normal law, before negative samples are cut to 0).
    #[must_use]
    pub fn mean(&self) -> f64 {
        match self {
            Self::Constant { value: mean }
            | Self::Uniform { mean, .. }
            | Self::Exponential { mean }
            | Self::Normal { mean, .. }
            | Self::Erlang { mean, .. } => *mean,
            Self::Empirical { points } => points
                .windows(2)
                .map(|w| (w[1][1] - w[0][1]) * (w[0][0] + w[1][0]) / 2.0)
                .sum(),
        }
    }
}

/// The value whose cumulative probability is `u`, linear between the points.
pub(super) fn empirical_quantile(points: &[[f64; 2]], u: f64) -> f64 {
    let Some(&[first, _]) = points.first() else {
        return 0.0;
    };
    for w in points.windows(2) {
        let ([x0, p0], [x1, p1]) = (w[0], w[1]);
        if u < p1 {
            return if p1 > p0 {
                x0 + (x1 - x0) * (u - p0) / (p1 - p0)
            } else {
                x0
            };
        }
    }
    points.last().map_or(first, |p| p[0])
}

/// A transition with its static priority (higher fires first).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub name: String,
    #[serde(default)]
    pub priority: i64,
    /// Where the transition is drawn (centre, in diagram units) in the view shown. Not used by
    /// the firing rules.
    #[serde(default)]
    pub position: [f32; 2],
    /// Where it is drawn in the other views.
    #[serde(default, skip_serializing_if = "Layouts::is_empty")]
    pub layouts: Layouts,
    /// Where its name is drawn.
    #[serde(default)]
    pub label: LabelPosition,
    /// Whether the bar stands or lies, in the view of the objects; the others may have it
    /// otherwise (see [`Transition::turn`]).
    #[serde(default)]
    pub orientation: Orientation,
    /// Its colours in the drawing, in every view. The firing rules do not use them.
    #[serde(default, skip_serializing_if = "NodeColors::is_empty")]
    pub color: NodeColors,
    /// How long a firing takes.
    #[serde(default)]
    pub delay: Delay,
    /// What the number of the token it takes adds to the delay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_unit: Option<PerUnit>,
    /// What it has otherwise for tokens of a colour, by name: if it takes tokens of any colour.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_colour: BTreeMap<String, ColourValues>,
    /// How many firings may be in progress at once in a timed run; `None` for no limit (as many
    /// as the tokens allow). A transition that takes no tokens has one firing at a time anyway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
    /// The Petri object it belongs to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<ObjectId>,
    /// In an instance of a template: which node of the template this is (see [`Place::role`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<u32>,
    /// How likely it is chosen when it competes for tokens with transitions of the same
    /// priority, as in PetriObjModelPaint: among those, it is chosen with this probability; 1
    /// (the default) means an equal share. Probabilities that do not add up to 1 are taken in
    /// proportion.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub probability: f64,
    /// Fields bound to symbols (see [`Net::apply_symbols`](crate::Net::apply_symbols)).
    #[serde(default, skip_serializing_if = "TransitionSymbols::is_empty")]
    pub symbols: TransitionSymbols,
}

impl Transition {
    /// How its bar is drawn in `view`.
    #[must_use]
    pub fn turn(&self, view: View) -> Orientation {
        match view {
            View::Net => self.layouts.net_turn,
            View::Objects => None,
            View::Folded => self.layouts.folded_turn,
        }
        .unwrap_or(self.orientation)
    }

    /// Changes how its bar is drawn in `view` only: in the other views the net has (`made`, see
    /// [`Net::views_made`](crate::Net::views_made)) it stays as it is.
    pub fn set_turn(&mut self, view: View, made: &[View], orientation: Orientation) {
        // A view the net does not have goes along with that of the objects, or this one.
        let now = |v: View, otherwise: Orientation| {
            if v == view {
                orientation
            } else if made.contains(&v) {
                self.turn(v)
            } else {
                otherwise
            }
        };
        let objects = now(View::Objects, orientation);
        let (net, folded) = (now(View::Net, objects), now(View::Folded, objects));
        self.orientation = objects;
        self.layouts.net_turn = (net != objects).then_some(net);
        // In an object it is not drawn in the folded view.
        self.layouts.folded_turn = (folded != objects && self.object.is_none()).then_some(folded);
    }
}

pub(super) fn one() -> f64 {
    1.0
}

#[allow(clippy::float_cmp, clippy::trivially_copy_pass_by_ref)]
fn is_one(x: &f64) -> bool {
    *x == 1.0
}
