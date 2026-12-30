//! Petri net model and firing rules, with no GUI or I/O dependencies.
//!
//! What an arc *means* is not hard-coded: every input arc names an [`ArcKind`], looked up in an
//! [`ArcKindRegistry`]. The built-in kinds (standard, inhibitor, dynamic priority, information,
//! hold) use the same mechanism that new modifications of the formalism use.

mod arc_kind;
mod color;
mod condition;
mod copies;
mod error;
mod net;
mod symbols;
mod token_time;

pub use arc_kind::{
    All, ArcKind, ArcKindRegistry, DynamicPriority, Hold, Information, Inhibitor, Standard,
};
pub use color::Rgb;
pub use condition::{Condition, Group, Measure, OfColour, Quantity, Sign, Test};
pub use copies::{CopyValues, Element};
pub use error::Error;
pub use net::{
    Arc, ArcBends, ArcColours, ArcEnds, ArcLook, ColourValues, CopyLook, CrossingLook,
    CrossingStyle, Delay, Direction, LabelPosition, Layouts, LineId, LinkLine, Marking, Net,
    NodeColors, NumberSource, Numbers, ObjectId, Orientation, Parameter, ParameterTarget,
    ParameterValue, PerUnit, PetriObject, Place, PlaceId, PortSpot, Route, Side, Taken, TakenFirst,
    Template, TokenColour, Transition, TransitionId, Unfolded, View,
};
pub use symbols::{Symbol, SymbolUses, TransitionSymbols};
pub use token_time::{OnTheWay, TokenTime};
