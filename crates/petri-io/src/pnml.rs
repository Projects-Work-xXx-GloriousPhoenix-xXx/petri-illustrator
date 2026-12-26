//! PNML (ISO/IEC 15909-2) for place/transition nets, with the extensions of PetriObjModelPaint.
//!
//! Reading takes the standard parts (places, transitions, arcs, names, markings, positions, arc
//! inscriptions) and the `toolspecific` elements of PetriObjModelPaint (`tool="PetriObjModel"`):
//! delays, priorities, and information, hold and dynamic-priority arcs. Pages are Petri objects,
//! and reference places (`referencePlace`) stand for the place they refer to.
//!
//! Writing produces the same PetriObjModelPaint elements, a page per object, so the net opens
//! there too. What PetriObjModelPaint has no element for (inhibitor arcs, channels, label positions,
//! orientation) goes into a separate `toolspecific tool="petri-illustrator"` element, which
//! other tools skip.

mod read;
mod write;

#[cfg(test)]
mod tests;

use petri_core::Net;

pub use read::from_pnml;
pub use write::to_pnml;

const NAMESPACE: &str = "http://www.pnml.org/version-2009/grammar/pnml";

const PT_NET: &str = "http://www.pnml.org/version-2009/grammar/ptnet";

const PETRI_OBJ: &str = "PetriObjModel";

const PETRI_OBJ_VERSION: &str = "2.8.1";

const OURS: &str = "petri-illustrator";

/// Errors when reading PNML.
#[derive(Debug)]
#[non_exhaustive]
pub enum PnmlError {
    /// Not well-formed XML.
    Xml(roxmltree::Error),
    /// Well-formed, but not a PNML net this reader understands.
    Invalid(String),
}

impl std::fmt::Display for PnmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Xml(e) => write!(f, "invalid XML: {e}"),
            Self::Invalid(why) => write!(f, "invalid PNML: {why}"),
        }
    }
}

impl std::error::Error for PnmlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Xml(e) => Some(e),
            Self::Invalid(_) => None,
        }
    }
}

impl From<roxmltree::Error> for PnmlError {
    fn from(e: roxmltree::Error) -> Self {
        Self::Xml(e)
    }
}

/// A net read from PNML, with what could not be carried over.
#[derive(Debug)]
pub struct Imported {
    pub net: Net,
    /// Parts of the file that were skipped or changed, in words, for the user.
    pub warnings: Vec<String>,
}

fn kebab<T: serde::de::DeserializeOwned>(value: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned())).ok()
}
