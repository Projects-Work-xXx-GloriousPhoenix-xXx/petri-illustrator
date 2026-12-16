//! Reading and writing nets.
//!
//! The native format is JSON with a format tag and version, so files stay readable when the
//! model grows. PNML ([`from_pnml`], [`to_pnml`]) is for exchange with other tools, among them
//! PetriObjModelPaint.

mod pnml;

pub use pnml::{Imported, PnmlError, from_pnml, to_pnml};

use petri_core::Net;
use serde::{Deserialize, Serialize};

/// Format tag written to every native file.
pub const FORMAT: &str = "petri-illustrator";
/// Current version of the native format.
pub const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Document<N> {
    format: String,
    version: u32,
    net: N,
}

/// Errors when reading a native file.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The text is not valid JSON for this format.
    Json(serde_json::Error),
    /// The file is not a petri-illustrator file.
    WrongFormat(String),
    /// The file was written by a newer version.
    UnsupportedVersion(u32),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(e) => write!(f, "invalid file: {e}"),
            Self::WrongFormat(tag) => write!(f, "not a {FORMAT} file (format `{tag}`)"),
            Self::UnsupportedVersion(v) => {
                write!(
                    f,
                    "format version {v} is newer than supported version {VERSION}"
                )
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

/// Writes `net` in the native format.
///
/// # Errors
/// Only if serialization fails, which should not happen for a valid net.
pub fn to_json(net: &Net) -> Result<String, Error> {
    let doc = Document {
        format: FORMAT.to_owned(),
        version: VERSION,
        net,
    };
    Ok(serde_json::to_string_pretty(&doc)?)
}

/// Reads a net in the native format.
///
/// # Errors
/// Invalid JSON, another format, or a newer version.
pub fn from_json(text: &str) -> Result<Net, Error> {
    let doc: Document<Net> = serde_json::from_str(text)?;
    if doc.format != FORMAT {
        return Err(Error::WrongFormat(doc.format));
    }
    if doc.version > VERSION {
        return Err(Error::UnsupportedVersion(doc.version));
    }
    Ok(doc.net)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut net = Net::new("round trip");
        let p = net.add_place("P", 2);
        let t = net.add_transition("T", 1);
        net.add_input(p, t, 1, "inhibitor");
        net.add_output(t, p, 1);

        let text = to_json(&net).unwrap();
        assert_eq!(from_json(&text).unwrap(), net);
    }

    #[test]
    fn rejects_other_formats_and_newer_versions() {
        let other = r#"{"format":"pnml","version":1,"net":{"name":"","places":[],"transitions":[],"arcs":[]}}"#;
        assert!(matches!(from_json(other), Err(Error::WrongFormat(_))));

        let newer = other
            .replace("pnml", FORMAT)
            .replace("\"version\":1", "\"version\":99");
        assert!(matches!(
            from_json(&newer),
            Err(Error::UnsupportedVersion(99))
        ));
    }
}
