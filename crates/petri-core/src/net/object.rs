//! Petri objects, their templates and parameters.

use super::Net;
use super::arc::Direction;
use super::node::Delay;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Index of a Petri object in its [`Net`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ObjectId(pub u32);

/// A Petri object: a named part of the net. Its places and transitions name it in their
/// `object` field. Objects share tokens only through reference places (see [`Place::reference`](crate::Place::reference)).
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
    /// [`Place::copy_references`](crate::Place::copy_references): a run has as many copies of it, each with
    /// its own tokens and its own random delays. What it shares with places outside it is one
    /// for all the copies. Inside another counted object, as many in each copy of that.
    #[serde(default = "one_object", skip_serializing_if = "is_one_object")]
    pub count: u32,
    /// The symbol its count is bound to (see [`Net::apply_symbols`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count_symbol: Option<String>,
    /// The object this one lies inside; `None` at the top level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ObjectId>,
    /// In a template's net: which object of the template this is. In an instance, an object
    /// inside it has the role of the template's object it comes from (see [`Place::role`](crate::Place::role)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<u32>,
    /// Drawn as one box instead of its contents. Not used by the firing rules.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    /// The name of the [`Template`] the object is an instance of. Its nodes, arcs and parameters
    /// come from the template (see [`Place::role`](crate::Place::role)). Not used by the firing rules.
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
            self.label_with(&self.count.to_string())
        }
    }

    /// The same with `count` for how many there are: the name of a symbol, say.
    #[must_use]
    pub fn label_with(&self, count: &str) -> String {
        format!("{} ×{count}", self.name)
    }
}

/// A pattern for Petri objects: a small net of its own, and the parameters each instance may set
/// differently. Its nodes have roles (see [`Place::role`](crate::Place::role)) that stay the same while it is edited;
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
    Probability {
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
    Probability(f64),
}
