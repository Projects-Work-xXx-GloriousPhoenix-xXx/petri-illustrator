use std::fmt;

use crate::{ObjectId, PlaceId, TransitionId};

/// Errors raised when a net refers to something that does not exist or breaks a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// No place with this id.
    UnknownPlace(PlaceId),
    /// No transition with this id.
    UnknownTransition(TransitionId),
    /// An arc names a kind that is not in the registry.
    UnknownArcKind(String),
    /// An output arc has a kind other than the standard one.
    NonStandardOutputArc(String),
    /// An output arc puts as many tokens as were taken, but its transition has no arc that takes
    /// all tokens of a place.
    NothingTakenWhole(TransitionId),
    /// A time of tokens is between places of which one does not exist.
    BadTokenTime(String),
    /// The numbers the tokens of a place start with, or get by a law, are not numbers from 0.
    BadNumbers(PlaceId),
    /// The transition is not enabled in the given marking.
    NotEnabled(TransitionId),
    /// An arc's weight is not allowed for its kind (zero, or negative where only positive
    /// weights are allowed).
    InvalidWeight { kind: String, weight: i64 },
    /// A transition's delay has a negative or non-finite parameter.
    InvalidDelay(TransitionId),
    /// A transition is limited to zero channels, so it could never fire.
    NoChannels(TransitionId),
    /// No Petri object with this id.
    UnknownObject(ObjectId),
    /// A Petri object lies inside itself, directly or through its parents.
    ObjectCycle(ObjectId),
    /// There are no copies of a Petri object: its count is zero.
    NoObjects(ObjectId),
    /// A reference place stands for itself, for no place, or for another reference place.
    BadReference(PlaceId),
    /// A transition's probability is not between 0 and 1.
    InvalidProbability(TransitionId),
    /// A field is bound to a symbol the net does not have.
    UnknownSymbol(String),
    /// A symbol's value does not fit a field bound to it (tokens that are not a whole number,
    /// a probability above 1, the mean of an empirical delay…).
    BadSymbolValue { symbol: String, field: &'static str },
    /// A symbol has an empty or repeated name, or a value that is not a finite number.
    BadSymbol(String),
    /// A colour of tokens the net does not have.
    UnknownColour(String),
    /// A colour of tokens has an empty or repeated name.
    BadColour(String),
    /// A transition puts tokens of the colour it took, but takes none of any colour.
    NoColourTaken(TransitionId),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPlace(id) => write!(f, "unknown place {}", id.0),
            Self::UnknownTransition(id) => write!(f, "unknown transition {}", id.0),
            Self::UnknownArcKind(kind) => write!(f, "unknown arc kind `{kind}`"),
            Self::NonStandardOutputArc(kind) => {
                write!(
                    f,
                    "output arcs must be standard or of all tokens, found `{kind}`"
                )
            }
            Self::NothingTakenWhole(id) => write!(
                f,
                "transition {} puts as many tokens as it took, but no arc of it takes all tokens",
                id.0
            ),
            Self::BadNumbers(id) => write!(
                f,
                "the numbers of the tokens of place {} must be from 0 on",
                id.0
            ),
            Self::BadTokenTime(name) => {
                write!(
                    f,
                    "the time of tokens `{name}` is of a place that is not there"
                )
            }
            Self::NotEnabled(id) => write!(f, "transition {} is not enabled", id.0),
            Self::InvalidDelay(id) => write!(f, "transition {} has an invalid delay", id.0),
            Self::NoChannels(id) => write!(f, "transition {} has no channels", id.0),
            Self::UnknownObject(id) => write!(f, "unknown Petri object {}", id.0),
            Self::ObjectCycle(id) => write!(f, "Petri object {} lies inside itself", id.0),
            Self::NoObjects(id) => write!(f, "the count of Petri object {} is zero", id.0),
            Self::BadReference(id) => {
                write!(f, "reference place {} does not stand for a place", id.0)
            }
            Self::InvalidProbability(id) => {
                write!(f, "transition {} has a probability outside 0..1", id.0)
            }
            Self::UnknownSymbol(name) => write!(f, "no parameter named `{name}`"),
            Self::BadSymbolValue { symbol, field } => {
                write!(
                    f,
                    "the value of parameter `{symbol}` does not fit a {field}"
                )
            }
            Self::BadSymbol(name) => write!(
                f,
                "parameter `{name}` has an empty or repeated name, or no finite value"
            ),
            Self::UnknownColour(name) => write!(f, "no colour of tokens named `{name}`"),
            Self::BadColour(name) => {
                write!(
                    f,
                    "the colour of tokens `{name}` has an empty or repeated name"
                )
            }
            Self::NoColourTaken(id) => write!(
                f,
                "transition {} puts tokens of any colour but takes none of any colour",
                id.0
            ),
            Self::InvalidWeight { kind, weight } => {
                write!(f, "a `{kind}` arc cannot have weight {weight}")
            }
        }
    }
}

impl std::error::Error for Error {}
