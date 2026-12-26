use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{ArcKindRegistry, Element, Error, Rgb, Symbol, TransitionSymbols};

/// Index of a place in its [`Net`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PlaceId(pub u32);

/// Index of a transition in its [`Net`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TransitionId(pub u32);

/// Index of a Petri object in its [`Net`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ObjectId(pub u32);

/// A Petri object: a named part of the net. Its places and transitions name it in their
/// `object` field. Objects share tokens only through reference places (see [`Place::reference`]).
///
/// An object may lie inside another, its `parent`. The nodes of an object are those that name it
/// and those of the objects inside it, at any depth. Nesting is structure only: as in
/// PetriObjModelPaint, the firing rules use each object's own priority.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PetriObject {
    pub name: String,
    /// In a conflict between transitions of different objects, the higher object priority wins
    /// first; then the transitions' own priorities decide. Only the object a transition names
    /// counts, not the objects around it.
    #[serde(default)]
    pub priority: i64,
    /// How many of this object there are, alike but for `copies` and
    /// [`Place::copy_references`]: a run has as many copies of it, each with
    /// its own tokens and its own random delays. What it shares with places outside it is one
    /// for all the copies. Inside another counted object, as many in each copy of that.
    #[serde(default = "one_object", skip_serializing_if = "is_one_object")]
    pub count: u32,
    /// The object this one lies inside; `None` at the top level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ObjectId>,
    /// In a template's net: which object of the template this is. In an instance, an object
    /// inside it has the role of the template's object it comes from (see [`Place::role`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<u32>,
    /// Drawn as one box instead of its contents. Not used by the firing rules.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    /// The name of the [`Template`] the object is an instance of. Its nodes, arcs and parameters
    /// come from the template (see [`Place::role`]). Not used by the firing rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// For an instance: its values of the template's parameters, by parameter name. A parameter
    /// without a value here has the template's value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, ParameterValue>,
    /// For a counted instance: the values its copies have of their own, over `values`, by copy.
    /// Copies past the end of the list have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<BTreeMap<String, ParameterValue>>,
    /// The symbols the numbers in those values are bound to (see [`Net::apply_symbols`]), by
    /// copy and parameter; of the first copy, those of `values`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copy_symbols: Vec<BTreeMap<String, String>>,
    /// For an instance: how far its template's layout is turned, in degrees, clockwise on the
    /// screen. Not used by the firing rules.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f32,
    /// For an object at the top level: how far its box in the folded view lies from where its
    /// nodes are in the view of the objects. Not used by the firing rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded_offset: Option<[f32; 2]>,
    /// The least size of its box when folded, chosen by the user; the box still grows for the
    /// names of its ports. Not used by the firing rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded_size: Option<[f32; 2]>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference
fn is_zero(x: &f32) -> bool {
    *x == 0.0
}

const fn one_object() -> u32 {
    1
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference
fn is_one_object(x: &u32) -> bool {
    *x == 1
}

impl PetriObject {
    /// The name as drawn: with `×200` after it if there are that many of the object.
    #[must_use]
    pub fn label(&self) -> String {
        if self.count == 1 {
            self.name.clone()
        } else {
            format!("{} ×{}", self.name, self.count)
        }
    }
}

/// A pattern for Petri objects: a small net of its own, and the parameters each instance may set
/// differently. Its nodes have roles (see [`Place::role`]) that stay the same while it is edited;
/// the nodes of its instances have the same roles.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    /// The pattern. It has no templates of its own. It may have objects, instances of other
    /// templates among them: then its instances have objects inside them as well.
    pub net: Net,
    /// Roles of the places that are inputs (places of its own, outside its objects): each
    /// instance connects them to a place outside it (they become reference places there), or
    /// leaves them as places of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
}

/// A value of the template that each instance may set differently.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    /// Shown in an instance's panel, and the key of its value there.
    pub name: String,
    pub target: ParameterTarget,
    /// The roles of the template's objects whose nodes it sets (the target's roles are those of
    /// nodes in each of them): a value of the whole reaching the objects inside, say the delay of
    /// every cashier of a hall. Empty for the template's own nodes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<u32>,
}

/// The field a [`Parameter`] stands for, by the roles of the template's nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "field", rename_all = "kebab-case")]
pub enum ParameterTarget {
    Delay {
        transition: u32,
    },
    Priority {
        transition: u32,
    },
    Channels {
        transition: u32,
    },
    Tokens {
        place: u32,
    },
    /// The weight of the arc between these nodes in this direction.
    Weight {
        place: u32,
        transition: u32,
        direction: Direction,
    },
}

/// A value of a [`Parameter`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ParameterValue {
    Delay(Delay),
    /// A priority or an arc weight.
    Number(i64),
    Tokens(u64),
    /// Channels; `None` for no limit.
    Channels(Option<u32>),
}

/// Where a node's name is drawn relative to the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LabelPosition {
    /// Chosen by the editor so that arcs and other nodes do not cover it.
    #[default]
    Auto,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
}

/// How a transition bar is drawn. Not used by the firing rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    /// A tall bar: arcs usually come from the left and right.
    #[default]
    Vertical,
    /// A wide bar: arcs usually come from above and below.
    Horizontal,
}

/// Which drawing of the net is shown: the net has three, and the nodes' `position` is that of the
/// one shown (see [`Net::view`]); the others are kept in [`Layouts`]. Not used by the firing
/// rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    /// The Petri net the model stands for: no objects, each reference place drawn as the place it
    /// stands for.
    Net,
    /// The Petri objects with their contents.
    #[default]
    Objects,
    /// The Petri objects folded into boxes.
    Folded,
}

impl View {
    pub const ALL: [View; 3] = [View::Net, View::Objects, View::Folded];

    /// A lowercase name, as files and tools spell it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            View::Net => "net",
            View::Objects => "objects",
            View::Folded => "folded",
        }
    }

    /// The view named `name` (see [`View::name`]).
    #[must_use]
    pub fn named(name: &str) -> Option<View> {
        View::ALL.into_iter().find(|v| v.name() == name)
    }
}

/// Where a node is drawn in the views not shown (see [`View`]); `None` where it has no place
/// of its own there yet. In the folded view a node inside an object lies where its object's box
/// puts it (see [`PetriObject::folded_offset`]); only the others have a place of their own.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Layouts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objects: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded: Option<[f32; 2]>,
    /// Where its name is drawn in the view of the net, if not as in the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_label: Option<LabelPosition>,
    /// How a transition's bar is drawn in the view of the net, if not as in that of the objects
    /// (see [`Transition::turn`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_turn: Option<Orientation>,
    /// How it is drawn in the folded view, if not as in that of the objects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded_turn: Option<Orientation>,
}

impl Layouts {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    #[must_use]
    pub fn get(&self, view: View) -> Option<[f32; 2]> {
        match view {
            View::Net => self.net,
            View::Objects => self.objects,
            View::Folded => self.folded,
        }
    }

    pub fn set(&mut self, view: View, at: Option<[f32; 2]>) {
        match view {
            View::Net => self.net = at,
            View::Objects => self.objects = at,
            View::Folded => self.folded = at,
        }
    }
}

/// A side of an object's box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Where on an object's box a line ends: the side, and how far from its middle (down or to the
/// right, in diagram units).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PortSpot {
    pub side: Side,
    pub along: f32,
}

/// The way of a link's line in one view.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Route {
    /// The points it bends at, from the reference place on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<[f32; 2]>,
    /// Where it leaves the box the reference place is folded into; chosen by the program if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<PortSpot>,
    /// Where it reaches the box of the place at its other end; chosen by the program if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<PortSpot>,
}

impl Route {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// How the link of a reference place is drawn. The firing rules do not use it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LinkLine {
    /// The place its line goes to: another place standing for the same one. The place it stands
    /// for if none (see [`Net::link_end`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<PlaceId>,
    /// Its way in the view of the objects.
    #[serde(default, skip_serializing_if = "Route::is_empty")]
    pub objects: Route,
    /// Its way in the folded view.
    #[serde(default, skip_serializing_if = "Route::is_empty")]
    pub folded: Route,
    /// Its colour, in every view; `None`: the usual one of links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
}

impl LinkLine {
    /// A straight line in the colour of this one, to `to` or to the place stood for: for a link
    /// that leads elsewhere now.
    #[must_use]
    pub fn redrawn(&self, to: Option<PlaceId>) -> Self {
        Self {
            to,
            color: self.color,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The way in `view`. The view of the net draws no links; it has the way of the objects.
    #[must_use]
    pub fn route(&self, view: View) -> &Route {
        match view {
            View::Folded => &self.folded,
            View::Net | View::Objects => &self.objects,
        }
    }

    pub fn route_mut(&mut self, view: View) -> &mut Route {
        match view {
            View::Folded => &mut self.folded,
            View::Net | View::Objects => &mut self.objects,
        }
    }
}

/// A place and its initial number of tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub initial_tokens: u64,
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
    /// `reference`. See [`Net::resolve_in`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copy_references: Vec<Option<PlaceId>>,
    /// For a place of its own in a counted object: whether it is one for all the copies of the
    /// innermost one around it, as a place shared with other objects is, and not one in each.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// For a reference place: how its link is drawn.
    #[serde(default, skip_serializing_if = "LinkLine::is_empty")]
    pub line: LinkLine,
    /// In an instance of a template: which node of the template this is. Nodes with the same
    /// role, in objects with the same role (see [`PetriObject::role`]), in instances of one
    /// template correspond.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<u32>,
    /// The symbol its initial tokens are bound to (see [`Net::apply_symbols`]).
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
fn empirical_quantile(points: &[[f64; 2]], u: f64) -> f64 {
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
    /// How long a firing takes.
    #[serde(default)]
    pub delay: Delay,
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
    /// Fields bound to symbols (see [`Net::apply_symbols`]).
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
    /// [`Net::views_made`]) it stays as it is.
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

fn one() -> f64 {
    1.0
}

#[allow(clippy::float_cmp, clippy::trivially_copy_pass_by_ref)]
fn is_one(x: &f64) -> bool {
    *x == 1.0
}

/// Which way an arc points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// Place → transition.
    Input,
    /// Transition → place.
    Output,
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

    /// Turns their order around, for the arc turned around.
    pub fn reverse(&mut self) {
        self.objects.reverse();
        if let Some(net) = &mut self.net {
            net.reverse();
        }
    }
}

/// An arc between a place and a transition. Its meaning is given by `kind`, an id in an
/// [`ArcKindRegistry`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arc {
    pub place: PlaceId,
    pub transition: TransitionId,
    pub direction: Direction,
    /// Tokens needed or taken; for a dynamic-priority arc, the factor (may be negative).
    pub weight: i64,
    pub kind: String,
    /// The symbol its weight is bound to (see [`Net::apply_symbols`]).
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

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference
fn is_middle_layer(order: &i32) -> bool {
    *order == 0
}

/// How a crossing of two lines is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CrossingStyle {
    /// One line goes over the other in a small arc.
    #[default]
    Hops,
    /// A dot where they cross.
    Dots,
    /// A hollow dot.
    Circles,
    /// A small cross.
    Crosses,
    /// They just cross.
    Plain,
}

impl CrossingStyle {
    pub const ALL: [Self; 5] = [
        Self::Hops,
        Self::Dots,
        Self::Circles,
        Self::Crosses,
        Self::Plain,
    ];

    /// Its name in files, in the settings and for AI assistants.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Hops => "hops",
            Self::Dots => "dots",
            Self::Circles => "circles",
            Self::Crosses => "crosses",
            Self::Plain => "plain",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }
}

/// A line that may cross others: that of an arc or of a link. Arcs of different kinds between
/// the same nodes lie side by side and count as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineId {
    Arc {
        place: PlaceId,
        transition: TransitionId,
        direction: Direction,
    },
    /// The link of this reference place.
    Link(PlaceId),
}

impl From<&Arc> for LineId {
    fn from(arc: &Arc) -> Self {
        Self::Arc {
            place: arc.place,
            transition: arc.transition,
            direction: arc.direction,
        }
    }
}

impl LineId {
    /// The same line where its places and transitions have other ids; `None` if one is gone.
    #[must_use]
    pub fn moved(
        self,
        place: &impl Fn(PlaceId) -> Option<PlaceId>,
        transition: &impl Fn(TransitionId) -> Option<TransitionId>,
    ) -> Option<Self> {
        Some(match self {
            Self::Arc {
                place: p,
                transition: t,
                direction,
            } => Self::Arc {
                place: place(p)?,
                transition: transition(t)?,
                direction,
            },
            Self::Link(p) => Self::Link(place(p)?),
        })
    }
}

/// What is chosen for one crossing of two lines. The firing rules do not use it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CrossingLook {
    /// The two lines, the lesser first.
    pub lines: [LineId; 2],
    /// Which it is of the crossings of the two, along the first of them.
    #[serde(default)]
    pub nth: u32,
    /// The view it is in: in another the lines go another way.
    #[serde(default)]
    pub view: View,
    /// That of the others if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<CrossingStyle>,
    /// The size of the mark, across, in the units of the drawing; that of the others if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
}

impl CrossingLook {
    /// The same crossing where the places and transitions have other ids (see
    /// [`LineId::moved`]).
    #[must_use]
    pub fn moved(
        self,
        place: &impl Fn(PlaceId) -> Option<PlaceId>,
        transition: &impl Fn(TransitionId) -> Option<TransitionId>,
    ) -> Option<Self> {
        let [a, b] = self.lines;
        let mut lines = [a.moved(place, transition)?, b.moved(place, transition)?];
        lines.sort_unstable();
        Some(Self { lines, ..self })
    }
}

/// Number of tokens in each place, indexed by [`PlaceId`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marking(Vec<u64>);

impl Marking {
    /// A marking of these tokens, in id order of the places.
    #[must_use]
    pub fn new(tokens: Vec<u64>) -> Self {
        Self(tokens)
    }

    /// Tokens in `place`, or `None` if the place does not exist.
    #[must_use]
    pub fn get(&self, place: PlaceId) -> Option<u64> {
        self.0.get(place.0 as usize).copied()
    }

    /// Tokens in every place, in id order.
    #[must_use]
    pub fn as_slice(&self) -> &[u64] {
        &self.0
    }

    /// Puts `tokens` back into `place` (for a firing that was interrupted).
    ///
    /// # Errors
    /// [`Error::UnknownPlace`] if there is none.
    pub fn give(&mut self, place: PlaceId, tokens: u64) -> Result<(), Error> {
        let slot = self.slot(place)?;
        *slot = slot.saturating_add(tokens);
        Ok(())
    }

    /// Takes `tokens` out of `place`, or as many as there are.
    ///
    /// # Errors
    /// [`Error::UnknownPlace`] if there is none.
    pub fn take(&mut self, place: PlaceId, tokens: u64) -> Result<(), Error> {
        let slot = self.slot(place)?;
        *slot = slot.saturating_sub(tokens);
        Ok(())
    }

    fn slot(&mut self, place: PlaceId) -> Result<&mut u64, Error> {
        self.0
            .get_mut(place.0 as usize)
            .ok_or(Error::UnknownPlace(place))
    }
}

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
    /// When a run that is wound on stops; empty if there is no such condition.
    #[serde(default, skip_serializing_if = "crate::Group::is_empty")]
    pub stop_when: crate::Group,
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

    /// Adds a place and returns its id.
    pub fn add_place(&mut self, name: impl Into<String>, initial_tokens: u64) -> PlaceId {
        self.places.push(Place {
            name: name.into(),
            initial_tokens,
            position: [0.0; 2],
            layouts: Layouts::default(),
            label: LabelPosition::Auto,
            object: None,
            reference: None,
            copy_references: Vec::new(),
            shared: false,
            line: LinkLine::default(),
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
            delay: Delay::default(),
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
        self.move_crossings(
            &|p| match p.cmp(&id) {
                std::cmp::Ordering::Less => Some(p),
                std::cmp::Ordering::Equal => None,
                std::cmp::Ordering::Greater => Some(PlaceId(p.0 - 1)),
            },
            &Some,
        );
        self.places.remove(id.0 as usize)
    }

    /// Adds a Petri object and returns its id.
    pub fn add_object(&mut self, name: impl Into<String>, priority: i64) -> ObjectId {
        self.objects.push(PetriObject {
            name: name.into(),
            priority,
            count: 1,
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

    /// Gives the lines of the crossings with a style of their own the new ids of their places and
    /// transitions; crossings of lines that are gone go too.
    pub fn move_crossings(
        &mut self,
        place: &impl Fn(PlaceId) -> Option<PlaceId>,
        transition: &impl Fn(TransitionId) -> Option<TransitionId>,
    ) {
        self.crossings = (self.crossings.iter())
            .filter_map(|c| c.moved(place, transition))
            .collect();
    }

    fn crossing_look(&self, lines: [LineId; 2], nth: u32) -> Option<&CrossingLook> {
        (self.crossings.iter()).find(|c| (c.lines, c.nth, c.view) == (lines, nth, self.view))
    }

    /// The style chosen for crossing number `nth` of two lines in the view shown, if any.
    #[must_use]
    pub fn crossing(&self, lines: [LineId; 2], nth: u32) -> Option<CrossingStyle> {
        self.crossing_look(lines, nth)?.style
    }

    /// The size chosen for the mark of a crossing in the view shown, if any.
    #[must_use]
    pub fn crossing_size(&self, lines: [LineId; 2], nth: u32) -> Option<f32> {
        self.crossing_look(lines, nth)?.size
    }

    /// Chooses the style of a crossing in the view shown; `None` for that of the others.
    pub fn set_crossing(&mut self, lines: [LineId; 2], nth: u32, style: Option<CrossingStyle>) {
        self.change_crossing(lines, nth, |look| look.style = style);
    }

    /// Chooses the size of the mark of a crossing in the view shown; `None` for that of the
    /// others.
    pub fn set_crossing_size(&mut self, lines: [LineId; 2], nth: u32, size: Option<f32>) {
        self.change_crossing(lines, nth, |look| look.size = size);
    }

    fn change_crossing(
        &mut self,
        mut lines: [LineId; 2],
        nth: u32,
        change: impl FnOnce(&mut CrossingLook),
    ) {
        lines.sort_unstable();
        let view = self.view;
        let at =
            (self.crossings.iter()).position(|c| (c.lines, c.nth, c.view) == (lines, nth, view));
        let at = at.unwrap_or_else(|| {
            self.crossings.push(CrossingLook {
                lines,
                nth,
                view,
                style: None,
                size: None,
            });
            self.crossings.len() - 1
        });
        change(&mut self.crossings[at]);
        // Nothing of its own any more.
        if self.crossings[at].style.is_none() && self.crossings[at].size.is_none() {
            self.crossings.remove(at);
        }
    }

    /// Forgets the styles of crossings whose lines are no longer there.
    pub fn tidy_crossings(&mut self) {
        if self.crossings.is_empty() {
            return;
        }
        let arcs: std::collections::HashSet<LineId> = self.arcs.iter().map(LineId::from).collect();
        let places = &self.places;
        let there = |line: &LineId| match line {
            LineId::Arc { .. } => arcs.contains(line),
            LineId::Link(p) => (places.get(p.0 as usize)).is_some_and(|p| p.reference.is_some()),
        };
        self.crossings.retain(|c| c.lines.iter().all(there));
    }

    /// Adds an input arc (place → transition) of the given kind.
    pub fn add_input(&mut self, place: PlaceId, transition: TransitionId, weight: i64, kind: &str) {
        self.arcs.push(Arc {
            place,
            transition,
            direction: Direction::Input,
            weight,
            kind: kind.to_owned(),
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
            weight_symbol: None,
            bends: ArcBends::default(),
            color: None,
            order: 0,
        });
    }

    /// The marking the net starts in.
    #[must_use]
    pub fn initial_marking(&self) -> Marking {
        Marking(
            self.places
                .iter()
                .map(|p| {
                    if p.reference.is_some() {
                        0
                    } else {
                        p.initial_tokens
                    }
                })
                .collect(),
        )
    }

    /// Checks that every arc points at existing nodes and names a registered kind, and that
    /// output arcs are standard.
    ///
    /// # Errors
    /// The first problem found.
    pub fn validate(&self, registry: &ArcKindRegistry) -> Result<(), Error> {
        for (i, transition) in self.transitions.iter().enumerate() {
            if !transition.delay.is_valid() {
                return Err(Error::InvalidDelay(TransitionId(index(i))));
            }
            if transition.channels == Some(0) {
                return Err(Error::NoChannels(TransitionId(index(i))));
            }
            if !(0.0..=1.0).contains(&transition.probability) {
                return Err(Error::InvalidProbability(TransitionId(index(i))));
            }
        }
        self.validate_symbols()?;
        for (i, object) in self.objects.iter().enumerate() {
            if object.count == 0 {
                return Err(Error::NoObjects(ObjectId(index(i))));
            }
            let Some(parent) = object.parent else {
                continue;
            };
            if parent.0 as usize >= self.objects.len() {
                return Err(Error::UnknownObject(parent));
            }
            // Walk up at most as many steps as there are objects: more means a cycle.
            let id = ObjectId(index(i));
            let mut at = Some(parent);
            for _ in 0..=self.objects.len() {
                match at {
                    Some(o) if o == id => return Err(Error::ObjectCycle(id)),
                    Some(o) => at = self.objects.get(o.0 as usize).and_then(|o| o.parent),
                    None => break,
                }
            }
        }
        for (i, place) in self.places.iter().enumerate() {
            let id = PlaceId(index(i));
            if let Some(o) = place.object
                && o.0 as usize >= self.objects.len()
            {
                return Err(Error::UnknownObject(o));
            }
            if let Some(target) = place.reference {
                let real = self
                    .places
                    .get(target.0 as usize)
                    .is_some_and(|t| t.reference.is_none());
                if target == id || !real {
                    return Err(Error::BadReference(id));
                }
            }
            if (place.copy_references.iter().flatten()).any(|r| r.0 as usize >= self.places.len()) {
                return Err(Error::BadReference(id));
            }
        }
        self.validate_copies(registry)?;
        for t in &self.transitions {
            if let Some(o) = t.object
                && o.0 as usize >= self.objects.len()
            {
                return Err(Error::UnknownObject(o));
            }
        }
        for arc in &self.arcs {
            if arc.place.0 as usize >= self.places.len() {
                return Err(Error::UnknownPlace(arc.place));
            }
            self.transition(arc.transition)?;
            let Some(kind) = registry.get(&arc.kind) else {
                return Err(Error::UnknownArcKind(arc.kind.clone()));
            };
            if arc.direction == Direction::Output && arc.kind != "standard" {
                return Err(Error::NonStandardOutputArc(arc.kind.clone()));
            }
            let signed = arc.direction == Direction::Input && kind.signed_weight();
            if arc.weight == 0 || (arc.weight < 0 && !signed) {
                return Err(Error::InvalidWeight {
                    kind: arc.kind.clone(),
                    weight: arc.weight,
                });
            }
        }
        Ok(())
    }

    /// Checks the values that copies have of their own.
    fn validate_copies(&self, registry: &ArcKindRegistry) -> Result<(), Error> {
        for i in 0..self.objects.len() {
            for (_, own) in self.copy_values(ObjectId(index(i))) {
                for value in own.values.into_iter().flatten() {
                    match (own.element, value) {
                        (Element::Transition(t), ParameterValue::Delay(d)) if !d.is_valid() => {
                            return Err(Error::InvalidDelay(t));
                        }
                        (Element::Transition(t), ParameterValue::Channels(Some(0))) => {
                            return Err(Error::NoChannels(t));
                        }
                        (Element::Arc(a), &ParameterValue::Number(weight)) => {
                            let arc = &self.arcs[a];
                            let signed = arc.direction == Direction::Input
                                && (registry.get(&arc.kind)).is_some_and(|k| k.signed_weight());
                            if weight == 0 || (weight < 0 && !signed) {
                                return Err(Error::InvalidWeight {
                                    kind: arc.kind.clone(),
                                    weight,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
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

    fn inputs(&self, t: TransitionId) -> impl Iterator<Item = &Arc> {
        self.arcs
            .iter()
            .filter(move |a| a.transition == t && a.direction == Direction::Input)
    }

    fn outputs(&self, t: TransitionId) -> impl Iterator<Item = &Arc> {
        self.arcs
            .iter()
            .filter(move |a| a.transition == t && a.direction == Direction::Output)
    }

    /// Whether `t` may fire in `marking`.
    ///
    /// # Errors
    /// An unknown transition, place or arc kind.
    pub fn is_enabled(
        &self,
        t: TransitionId,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<bool, Error> {
        self.transition(t)?;
        self.allow(self.inputs(t), marking, registry)
    }

    /// Whether all these input arcs of a transition allow it to fire in `marking`. For a caller
    /// that keeps the arcs of each transition: finding them goes through all arcs of the net.
    ///
    /// # Errors
    /// An unknown place or arc kind.
    pub fn allow<'a>(
        &self,
        inputs: impl Iterator<Item = &'a Arc>,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<bool, Error> {
        for arc in inputs {
            let kind = kind_of(registry, arc)?;
            let place = self.resolve(arc.place);
            let tokens = marking.get(place).ok_or(Error::UnknownPlace(place))?;
            if !kind.enables(arc.weight, tokens) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Sum of the priority bonuses of the input arcs of `t` in `marking`. Conflicts are resolved
    /// by this first, then by the static [`Transition::priority`], then at random.
    ///
    /// # Errors
    /// An unknown transition, place or arc kind.
    pub fn dynamic_priority(
        &self,
        t: TransitionId,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<i64, Error> {
        self.bonus(self.inputs(t), marking, registry)
    }

    /// Like [`Net::dynamic_priority`], of a transition with these input arcs.
    ///
    /// # Errors
    /// An unknown place or arc kind.
    pub fn bonus<'a>(
        &self,
        inputs: impl Iterator<Item = &'a Arc>,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<i64, Error> {
        let mut bonus: i64 = 0;
        for arc in inputs {
            let kind = kind_of(registry, arc)?;
            let place = self.resolve(arc.place);
            let tokens = marking.get(place).ok_or(Error::UnknownPlace(place))?;
            bonus = bonus.saturating_add(kind.priority_bonus(arc.weight, tokens));
        }
        Ok(bonus)
    }

    /// Fires `t`: takes tokens through its input arcs and puts tokens through its output arcs.
    ///
    /// # Errors
    /// [`Error::NotEnabled`] if `t` may not fire, or an unknown transition, place or arc kind.
    pub fn fire(
        &self,
        t: TransitionId,
        marking: &mut Marking,
        registry: &ArcKindRegistry,
    ) -> Result<(), Error> {
        if !self.is_enabled(t, marking, registry)? {
            return Err(Error::NotEnabled(t));
        }
        self.take(self.inputs(t), marking, registry)?;
        self.put(self.outputs(t), marking)
    }

    /// The first half of a timed firing: takes the tokens of the input arcs of a transition that
    /// they allow to fire. Returns what was taken from which place, to give it back if the firing
    /// is interrupted.
    ///
    /// # Errors
    /// An unknown place or arc kind.
    pub fn take<'a>(
        &self,
        inputs: impl Iterator<Item = &'a Arc>,
        marking: &mut Marking,
        registry: &ArcKindRegistry,
    ) -> Result<Vec<(PlaceId, u64)>, Error> {
        let mut taken = Vec::new();
        for arc in inputs {
            let kind = kind_of(registry, arc)?;
            let place = self.resolve(arc.place);
            let slot = marking.slot(place)?;
            let n = kind.consumes(arc.weight, *slot).min(*slot);
            if n > 0 {
                *slot -= n;
                taken.push((place, n));
            }
        }
        Ok(taken)
    }

    /// The second half of a timed firing: puts the tokens of the output arcs.
    ///
    /// # Errors
    /// An unknown place.
    pub fn put<'a>(
        &self,
        outputs: impl Iterator<Item = &'a Arc>,
        marking: &mut Marking,
    ) -> Result<(), Error> {
        for arc in outputs {
            marking.give(
                self.resolve(arc.place),
                u64::try_from(arc.weight).unwrap_or(0),
            )?;
        }
        Ok(())
    }

    /// Whether a firing in progress of a transition with these input arcs has to stop: one whose
    /// condition must hold during the whole firing (a hold arc) no longer allows it in `marking`.
    ///
    /// # Errors
    /// An unknown place or arc kind.
    pub fn interrupt<'a>(
        &self,
        inputs: impl Iterator<Item = &'a Arc>,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<bool, Error> {
        for arc in inputs {
            let kind = kind_of(registry, arc)?;
            if !kind.holds() {
                continue;
            }
            let place = self.resolve(arc.place);
            let tokens = marking.get(place).ok_or(Error::UnknownPlace(place))?;
            if !kind.enables(arc.weight, tokens) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn kind_of<'r>(registry: &'r ArcKindRegistry, arc: &Arc) -> Result<&'r dyn crate::ArcKind, Error> {
    registry
        .get(&arc.kind)
        .ok_or_else(|| Error::UnknownArcKind(arc.kind.clone()))
}

pub(crate) fn index(i: usize) -> u32 {
    u32::try_from(i).expect("more than u32::MAX nodes in a net")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mean of many samples, with a fixed stream of uniform numbers.
    fn sample_mean(delay: &Delay) -> f64 {
        let mut x = 0x2545_f491_4f6c_dd1d_u64;
        let mut unit = || {
            // xorshift64*: enough for a test.
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            #[allow(clippy::cast_precision_loss)]
            let u = (x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1_u64 << 53) as f64;
            u
        };
        let n = 200_000;
        (0..n).map(|_| delay.sample(&mut unit)).sum::<f64>() / f64::from(n)
    }

    #[test]
    fn samples_of_each_law_average_to_its_mean() {
        let laws = [
            Delay::Uniform {
                mean: 4.0,
                spread: 1.0,
            },
            Delay::Exponential { mean: 2.0 },
            Delay::Normal {
                mean: 10.0,
                deviation: 2.0,
            },
            Delay::Erlang {
                mean: 6.0,
                shape: 3,
            },
            Delay::Empirical {
                points: vec![[1.0, 0.0], [2.0, 0.5], [6.0, 1.0]],
            },
        ];
        for law in laws {
            assert!(law.is_valid(), "{law:?}");
            let mean = sample_mean(&law);
            assert!(
                (mean - law.mean()).abs() < 0.02 * law.mean(),
                "{law:?}: {mean} against {}",
                law.mean()
            );
        }
    }

    #[test]
    fn an_empirical_law_follows_its_points() {
        let points = vec![[1.0, 0.0], [2.0, 0.5], [6.0, 1.0]];
        let delay = Delay::Empirical {
            points: points.clone(),
        };
        // The mean: half between 1 and 2, half between 2 and 6.
        assert!((delay.mean() - (0.5 * 1.5 + 0.5 * 4.0)).abs() < 1e-12);
        for (u, x) in [(0.0, 1.0), (0.25, 1.5), (0.5, 2.0), (0.75, 4.0)] {
            assert!((empirical_quantile(&points, u) - x).abs() < 1e-12, "{u}");
        }
        let bad = |points: Vec<[f64; 2]>| !Delay::Empirical { points }.is_valid();
        assert!(bad(vec![[1.0, 0.0]]), "one point");
        assert!(bad(vec![[1.0, 0.1], [2.0, 1.0]]), "not from 0");
        assert!(bad(vec![[1.0, 0.0], [2.0, 0.9]]), "not to 1");
        assert!(bad(vec![[2.0, 0.0], [1.0, 1.0]]), "values go down");
        assert!(
            bad(vec![[1.0, 0.0], [2.0, 0.6], [3.0, 0.5], [4.0, 1.0]]),
            "F goes down"
        );
        assert!(
            !Delay::Erlang {
                mean: 1.0,
                shape: 0
            }
            .is_valid()
        );
    }

    #[test]
    fn new_laws_are_written_with_their_names() {
        let json = serde_json::to_string(&Delay::Erlang {
            mean: 2.0,
            shape: 4,
        })
        .unwrap();
        assert_eq!(json, r#"{"law":"erlang","mean":2.0,"shape":4}"#);
        let normal: Delay =
            serde_json::from_str(r#"{"law":"normal","mean":1.0,"deviation":0.5}"#).unwrap();
        assert_eq!(
            normal,
            Delay::Normal {
                mean: 1.0,
                deviation: 0.5
            }
        );
    }

    /// P0 --2--> T0 --1--> P1, with an inhibitor arc from P1 to T0.
    fn sample() -> (Net, PlaceId, PlaceId, TransitionId) {
        let mut net = Net::new("sample");
        let p0 = net.add_place("P0", 4);
        let p1 = net.add_place("P1", 0);
        let t0 = net.add_transition("T0", 0);
        net.add_input(p0, t0, 2, "standard");
        net.add_input(p1, t0, 2, "inhibitor");
        net.add_output(t0, p1, 1);
        (net, p0, p1, t0)
    }

    #[test]
    fn fires_until_inhibited() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, p0, p1, t0) = sample();
        net.validate(&registry).unwrap();
        let mut m = net.initial_marking();

        net.fire(t0, &mut m, &registry).unwrap();
        assert_eq!((m.get(p0), m.get(p1)), (Some(2), Some(1)));

        net.fire(t0, &mut m, &registry).unwrap();
        assert_eq!((m.get(p0), m.get(p1)), (Some(0), Some(2)));

        assert_eq!(net.fire(t0, &mut m, &registry), Err(Error::NotEnabled(t0)));
    }

    #[test]
    fn dynamic_priority_counts_weighted_tokens() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, p0, _, t0) = sample();
        net.add_input(p0, t0, 3, "dynamic-priority");
        let m = net.initial_marking();
        assert_eq!(net.dynamic_priority(t0, &m, &registry), Ok(12));
    }

    #[test]
    fn only_dynamic_priority_arcs_may_have_negative_weight() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, p0, _, t0) = sample();
        net.add_input(p0, t0, -2, "dynamic-priority");
        net.validate(&registry).unwrap();
        assert_eq!(
            net.dynamic_priority(t0, &net.initial_marking(), &registry),
            Ok(-8)
        );

        net.add_input(p0, t0, -1, "inhibitor");
        assert!(matches!(
            net.validate(&registry),
            Err(Error::InvalidWeight { .. })
        ));
        net.arcs.pop();
        net.add_input(p0, t0, 0, "dynamic-priority");
        assert!(matches!(
            net.validate(&registry),
            Err(Error::InvalidWeight { .. })
        ));
    }

    #[test]
    fn removing_nodes_drops_their_arcs_and_shifts_ids() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, p0, p1, t0) = sample();
        let t1 = net.add_transition("T1", 0);
        net.add_input(p1, t1, 1, "standard");
        net.add_output(t1, p0, 1);

        net.remove_place(p0).unwrap();
        // Only the arcs of P1 are left, and P1 is now place 0.
        assert!(net.arcs.iter().all(|a| a.place == PlaceId(0)));
        assert_eq!(net.arcs.len(), 3);

        net.remove_transition(t0).unwrap();
        assert_eq!(net.transitions.len(), 1);
        assert_eq!(net.arcs.len(), 1);
        assert_eq!(net.arcs[0].transition, TransitionId(0));
        net.validate(&registry).unwrap();

        assert_eq!(
            net.remove_place(PlaceId(5)),
            Err(Error::UnknownPlace(PlaceId(5)))
        );
    }

    #[test]
    fn rejects_unknown_kind_and_non_standard_output() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, p0, _, t0) = sample();
        net.add_input(p0, t0, 1, "teleport");
        assert_eq!(
            net.validate(&registry),
            Err(Error::UnknownArcKind("teleport".into()))
        );

        let (mut net, p0, _, t0) = sample();
        net.arcs.push(Arc {
            place: p0,
            transition: t0,
            direction: Direction::Output,
            weight: 1,
            kind: "inhibitor".into(),
            weight_symbol: None,
            bends: ArcBends::default(),
            color: None,
            order: 0,
        });
        assert_eq!(
            net.validate(&registry),
            Err(Error::NonStandardOutputArc("inhibitor".into()))
        );
    }

    /// Two objects sharing `Queue` through a reference place.
    fn two_objects() -> (Net, PlaceId, PlaceId, PlaceId) {
        let mut net = Net::new("objects");
        let source = net.add_object("Source", 0);
        let sink = net.add_object("Sink", 1);
        let queue = net.add_place("Queue", 2);
        let done = net.add_place("Done", 0);
        let reference = net.add_place("ignored", 7);
        net.places[queue.0 as usize].object = Some(source);
        net.places[reference.0 as usize].object = Some(sink);
        net.places[reference.0 as usize].reference = Some(queue);
        let serve = net.add_transition("Serve", 0);
        net.transitions[serve.0 as usize].object = Some(sink);
        net.add_input(reference, serve, 1, "standard");
        net.add_output(serve, done, 1);
        (net, queue, done, reference)
    }

    #[test]
    fn a_reference_place_uses_the_tokens_of_its_place() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, queue, done, reference) = two_objects();
        net.validate(&registry).unwrap();
        let mut m = net.initial_marking();
        assert_eq!(m.get(reference), Some(0));
        let serve = TransitionId(0);
        net.fire(serve, &mut m, &registry).unwrap();
        net.fire(serve, &mut m, &registry).unwrap();
        assert_eq!((m.get(queue), m.get(done)), (Some(0), Some(2)));
        assert!(!net.is_enabled(serve, &m, &registry).unwrap());
        // "ignored" is the reference's own name: it is called so in its object.
        assert_eq!(net.place_name(reference), "ignored");
        net.places[reference.0 as usize].name.clear();
        assert_eq!(net.place_name(reference), "Queue");
        assert_eq!(net.qualified_place_name(reference), "Source.Queue");
        assert_eq!(net.qualified_transition_name(serve), "Sink.Serve");
        assert_eq!(net.object_priority(serve), 1);
    }

    #[test]
    fn removing_a_place_removes_its_references() {
        let (mut net, queue, ..) = two_objects();
        net.remove_place(queue).unwrap();
        assert_eq!(net.places.len(), 1);
        assert_eq!(net.places[0].name, "Done");
        assert!(net.arcs.iter().all(|a| a.direction == Direction::Output));
    }

    #[test]
    fn nested_objects_have_paths_and_lose_no_children_when_one_goes() {
        let mut net = Net::default();
        let bank = net.add_object("Bank", 0);
        let hall = net.add_object("Hall", 0);
        let cashier = net.add_object("Cashier 1", 2);
        net.objects[hall.0 as usize].parent = Some(bank);
        net.objects[cashier.0 as usize].parent = Some(hall);
        let p = net.add_place("Queue", 0);
        net.places[p.0 as usize].object = Some(hall);
        net.validate(&ArcKindRegistry::default()).unwrap();
        assert_eq!(net.object_path(cashier), "Bank.Hall.Cashier 1");
        assert_eq!(net.ancestors(cashier), vec![hall, bank]);
        assert!(net.within(cashier, bank) && !net.within(bank, cashier));
        assert_eq!(net.children(Some(bank)), vec![hall]);
        assert_eq!(net.children(None), vec![bank]);
        // The hall goes: its place and its cashier are now in the bank.
        net.remove_object(hall).unwrap();
        assert_eq!(net.places[p.0 as usize].object, Some(bank));
        assert_eq!(net.objects[1].name, "Cashier 1");
        assert_eq!(net.objects[1].parent, Some(bank));
        assert_eq!(net.object_path(ObjectId(1)), "Bank.Cashier 1");
    }

    #[test]
    fn an_object_inside_itself_is_refused() {
        let mut net = Net::default();
        let a = net.add_object("A", 0);
        let b = net.add_object("B", 0);
        net.objects[a.0 as usize].parent = Some(b);
        net.objects[b.0 as usize].parent = Some(a);
        let registry = ArcKindRegistry::default();
        assert!(matches!(
            net.validate(&registry),
            Err(Error::ObjectCycle(_))
        ));
        assert_eq!(net.ancestors(a), vec![b]);
        net.objects[b.0 as usize].parent = Some(ObjectId(7));
        assert_eq!(
            net.validate(&registry),
            Err(Error::UnknownObject(ObjectId(7)))
        );
    }

    #[test]
    fn removing_an_object_keeps_its_nodes() {
        let (mut net, queue, _, reference) = two_objects();
        net.remove_object(ObjectId(0)).unwrap();
        assert_eq!(net.places[queue.0 as usize].object, None);
        assert_eq!(net.places[reference.0 as usize].object, Some(ObjectId(0)));
        assert_eq!(net.objects[0].name, "Sink");
    }

    #[test]
    fn bad_references_and_objects_are_refused() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, _, done, reference) = two_objects();
        net.places[done.0 as usize].reference = Some(reference);
        assert_eq!(net.validate(&registry), Err(Error::BadReference(done)));
        net.places[done.0 as usize].reference = None;
        net.transitions[0].object = Some(ObjectId(9));
        assert_eq!(
            net.validate(&registry),
            Err(Error::UnknownObject(ObjectId(9)))
        );
    }

    #[test]
    fn a_net_has_the_views_it_says_or_those_it_has_a_layout_for() {
        let mut net = Net::new("views");
        let p = net.add_place("P", 0);
        assert_eq!(net.views_made(), [View::Net]);

        let o = net.add_object("O", 0);
        assert_eq!(net.views_made(), [View::Objects]);
        net.objects[o.0 as usize].folded_offset = Some([0.0, 0.0]);
        assert_eq!(net.views_made(), [View::Objects, View::Folded]);
        net.places[p.0 as usize].layouts.net = Some([1.0, 2.0]);
        assert_eq!(net.views_made(), View::ALL);

        // What it says goes before what it has a layout for; objects are never without theirs.
        net.views = vec![View::Net];
        assert_eq!(net.views_made(), [View::Net, View::Objects]);
        assert!(!net.has_view(View::Folded));
    }

    #[test]
    fn a_transition_is_turned_in_one_view_only() {
        let mut net = Net::new("turns");
        let t = net.add_transition("T", 0);
        let t = &mut net.transitions[t.0 as usize];
        let turns = |t: &Transition| View::ALL.map(|v| t.turn(v));
        let (up, flat) = (Orientation::Vertical, Orientation::Horizontal);
        t.set_turn(View::Objects, &View::ALL, flat);
        assert_eq!(turns(t), [up, flat, up]);
        t.set_turn(View::Net, &View::ALL, flat);
        assert_eq!(turns(t), [flat, flat, up]);
        t.set_turn(View::Folded, &View::ALL, flat);
        assert!(t.layouts.is_empty(), "nothing kept where all are alike");
        // Views the net does not have go along.
        t.set_turn(View::Net, &[View::Net], up);
        assert_eq!(turns(t), [up; 3]);
        assert!(t.layouts.is_empty());
    }
}
