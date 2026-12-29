//! The files of an export and where they go.

use super::window::display;
use super::{Group, Picture};
use crate::i18n::Language;
use eframe::egui::Color32;
use petri_core::CrossingStyle;
use std::path::{Path, PathBuf};

/// What to export, and how: the settings of the export window.
#[derive(Debug, Clone)]
pub(crate) struct Settings {
    pub(crate) open: bool,
    /// As the coursework figures; otherwise as the canvas.
    pub(crate) textbook: bool,
    /// The Petri net the model stands for: references fused into their places, no objects.
    pub(crate) net: bool,
    /// The Petri-object model: objects in frames, links between them (its view of the objects).
    pub(crate) model: bool,
    /// The Petri-object model folded: objects as boxes (its folded view).
    pub(crate) folded: bool,
    pub(crate) objects: bool,
    pub(crate) templates: bool,
    pub(crate) scheme: bool,
    pub(crate) png: bool,
    pub(crate) scale: f32,
    pub(crate) transparent: bool,
    /// The language of the words added to the pictures ("an instance of"); `None`: the
    /// interface's.
    pub(crate) language: Option<Language>,
    /// How crossing lines are drawn; `None`: as in the window.
    pub(crate) crossings: Option<CrossingStyle>,
    /// The same where a link between objects is one of the lines.
    pub(crate) link_crossings: Option<CrossingStyle>,
    /// How large the marks of crossings are, of arcs and of links; `None`: as in the window.
    pub(crate) mark_sizes: [Option<f32>; 2],
    /// Single crossings with a style or a size of their own are drawn as the others too.
    pub(crate) all_crossings: bool,
    /// The names of the colours of tokens beside their dots, for print without colours.
    pub(crate) colour_names: bool,
    /// Fields bound to a parameter of the model by its name; `None`: as in the window.
    pub(crate) parameter_names: Option<bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            open: false,
            textbook: true,
            net: true,
            model: true,
            folded: false,
            objects: false,
            templates: true,
            scheme: false,
            png: false,
            scale: 2.0,
            transparent: false,
            language: None,
            crossings: None,
            link_crossings: None,
            mark_sizes: [None; 2],
            all_crossings: false,
            colour_names: false,
            parameter_names: None,
        }
    }
}

impl Settings {
    /// Whether crossings are drawn in any way but as in the window.
    pub(crate) fn chooses_crossings(&self) -> bool {
        self.crossings.is_some()
            || self.link_crossings.is_some()
            || self.mark_sizes != [None; 2]
            || self.all_crossings
    }

    /// Crossings as in the window again.
    pub(crate) fn crossings_as_in_window(&mut self) {
        (self.crossings, self.link_crossings) = (None, None);
        self.mark_sizes = [None; 2];
        self.all_crossings = false;
    }

    pub(crate) fn extension(&self) -> &'static str {
        if self.png { "png" } else { "svg" }
    }

    pub(crate) fn background(&self) -> Option<Color32> {
        (!self.transparent).then_some(Color32::WHITE)
    }
}

/// A file name made of `parts`, without characters Windows refuses.
pub(crate) fn file_name(parts: &[&str], extension: &str) -> String {
    let name: String = parts
        .iter()
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.trim())
        .collect::<Vec<_>>()
        .join(" - ")
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = if name.is_empty() {
        "net".to_owned()
    } else {
        name
    };
    format!("{name}.{extension}")
}

/// The Petri net a Petri-object model stands for: every reference place fused into the place it
/// stands for (its arcs moved there), and no objects or templates.
pub(crate) fn fused(model: &petri_core::Net) -> petri_core::Net {
    let mut net = model.clone();
    // Where the copies of an object lead to places of their own, an arc to each.
    let more = crate::diagram::arcs_of_copies(model);
    net.arcs.extend(more.into_iter().map(|(_, arc)| arc));
    let targets: Vec<petri_core::PlaceId> = net.arcs.iter().map(|a| net.resolve(a.place)).collect();
    for (arc, place) in net.arcs.iter_mut().zip(targets) {
        arc.place = place;
        // Drawn as a plain net: with the bends of the view it was in, whatever it shows then.
        arc.bends = petri_core::ArcBends {
            objects: arc.bends.get(model.view).to_vec(),
            objects_ends: arc.bends.ends(model.view),
            ..petri_core::ArcBends::default()
        };
    }
    net.move_crossings(&|p| Some(model.resolve(p)), &Some);
    net.move_number_sources(&|p| Some(model.resolve(p)));
    // So are the styles of its single crossings.
    net.crossings.retain(|c| c.view == model.view);
    for crossing in &mut net.crossings {
        crossing.view = petri_core::View::Objects;
    }
    let references: Vec<petri_core::PlaceId> = net
        .places
        .iter()
        .enumerate()
        .filter(|(_, p)| p.reference.is_some())
        .map(|(i, _)| crate::diagram::place_id(i))
        .collect();
    // Names stay where the view it was in draws them.
    for n in crate::diagram::nodes(model) {
        let label = n.label(model);
        match n {
            crate::diagram::Node::Place(p) => net.places[p.0 as usize].label = label,
            crate::diagram::Node::Transition(t) => {
                let t = &mut net.transitions[t.0 as usize];
                t.label = label;
                t.orientation = t.turn(model.view);
                t.layouts.net_turn = None;
                t.layouts.folded_turn = None;
            }
        }
    }
    net.remove_places(&references);
    for place in &mut net.places {
        place.object = None;
        place.shared = false;
    }
    for transition in &mut net.transitions {
        transition.object = None;
    }
    net.objects.clear();
    net.templates.clear();
    net
}

/// Where each of several pictures goes in `root`: the net and the scheme in it, objects and
/// templates in folders of their own.
pub(crate) fn layout(
    root: &Path,
    pictures: Vec<Picture>,
    extension: &str,
) -> Vec<(PathBuf, Picture)> {
    pictures
        .into_iter()
        .map(|picture| {
            let name = match picture.group {
                Group::Net => "petri-net",
                Group::Model => "petri-object-model",
                Group::Folded => "petri-object-model-folded",
                Group::Scheme => "object-links",
                Group::Object | Group::Template => picture.name.as_str(),
            };
            let file = file_name(&[name], extension);
            let path = match picture.group.folder() {
                Some(folder) => root.join(folder).join(file),
                None => root.join(file),
            };
            (path, picture)
        })
        .collect()
}

/// Writes `pictures` as files at their paths, making folders as needed; `step` is told of each
/// before it is written. Returns the first error.
pub(crate) fn write(
    pictures: &[(PathBuf, Picture)],
    settings: &Settings,
    mut step: impl FnMut(usize, &Path),
) -> Result<(), String> {
    for (k, (path, picture)) in pictures.iter().enumerate() {
        step(k, path);
        let bytes = if settings.png {
            picture.png(settings.background(), settings.scale)?
        } else {
            picture.svg(settings.background()).into_bytes()
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", display(parent)))?;
        }
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", display(path)))?;
    }
    Ok(())
}
