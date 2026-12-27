//! The file of a library: templates as JSON, and a picture of each for the site.

use std::collections::BTreeMap;

use petri_core::{ArcKindRegistry, Template};
use serde::{Deserialize, Serialize};

use crate::templates::inner_templates;

const FORMAT: &str = "petri-illustrator-library";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    /// Those a template is made of come before it.
    templates: Vec<Template>,
    /// SVG of the templates, by name: only for the site; the program draws its own.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pictures: BTreeMap<String, String>,
}

/// What a file says of itself, read before its templates: a newer version may hold others.
#[derive(Deserialize)]
struct Head {
    format: Option<String>,
    version: Option<u32>,
}

pub(super) fn write(
    templates: Vec<Template>,
    pictures: BTreeMap<String, String>,
) -> Result<String, String> {
    let file = File {
        format: FORMAT.to_owned(),
        version: VERSION,
        templates,
        pictures,
    };
    serde_json::to_string_pretty(&file).map_err(|e| e.to_string())
}

/// The templates of a library file, each whole: with those it is made of, and none inside itself.
pub(super) fn read(text: &str, registry: &ArcKindRegistry) -> Result<Vec<Template>, String> {
    let wrong = || "not a file of a template library".to_owned();
    let head: Head = serde_json::from_str(text).map_err(|_| wrong())?;
    if head.format.as_deref() != Some(FORMAT) {
        return Err(wrong());
    }
    if head.version.unwrap_or(VERSION) > VERSION {
        return Err("the library file is of a newer version of the program".to_owned());
    }
    let file: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let templates = file.templates;
    for (i, t) in templates.iter().enumerate() {
        if t.name.trim().is_empty() || templates[..i].iter().any(|u| u.name == t.name) {
            return Err(format!(
                "the template `{}` has an empty or repeated name",
                t.name
            ));
        }
        t.net
            .validate(registry)
            .map_err(|e| format!("the template `{}`: {e}", t.name))?;
        for o in &t.net.objects {
            let Some(inner) = &o.template else { continue };
            if !templates.iter().any(|u| u.name == *inner) {
                return Err(format!(
                    "the template `{}` is made of `{inner}`, which the file lacks",
                    t.name
                ));
            }
            if inner == &t.name || inner_templates(&templates, inner).contains(&t.name) {
                return Err(format!("the template `{}` lies inside itself", t.name));
            }
        }
    }
    Ok(templates)
}
