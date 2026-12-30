//! Opening and saving files, and the question about unsaved changes.

use super::{App, Pending};
use crate::canvas::View;
use crate::i18n::{tr, trf};
use eframe::egui;
use eframe::egui::Key;
use petri_core::Net;
use std::path::{Path, PathBuf};

/// Files in File → Open Recent.
const RECENT_LIMIT: usize = 10;

/// Whether `path` is a PNML file (by its extension); anything else is read as native JSON.
fn is_pnml(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pnml") || e.eq_ignore_ascii_case("xml"))
}

impl App {
    /// Puts `path` at the top of the recent files.
    fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT_LIMIT);
    }

    pub(crate) fn recent(&self) -> &[PathBuf] {
        &self.recent
    }

    /// Whether a question about saving is shown.
    pub(crate) fn asks_to_save(&self) -> bool {
        self.pending.is_some() || self.draft.is_some()
    }

    /// Whether a window waits for an answer: the keys are for it, not for the net.
    pub(crate) fn asks(&self) -> bool {
        self.asks_to_save()
            || self.new_document.is_some()
            || self.colours_off_asked
            || self.library_windows.open()
            || !self.recovery.found.is_empty()
    }

    pub(crate) fn request_new(&mut self, ctx: &egui::Context, new: crate::new_ui::NewDocument) {
        self.request(ctx, Pending::New(new));
    }

    /// Opens `path`, or a file the user picks, after asking about unsaved changes.
    pub(crate) fn request_open(&mut self, ctx: &egui::Context, path: Option<PathBuf>) {
        self.request(ctx, path.map_or(Pending::Open, Pending::OpenPath));
    }

    fn new_net(&mut self, new: &crate::new_ui::NewDocument) {
        self.load(crate::new_ui::document(&new.name, new.kind), None);
        self.view = View::default();
        self.fit_requested = false;
        self.info(tr("New net."));
    }

    pub(super) fn open(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(tr("Petri net"), &["pnml", "json"])
            .add_filter(tr("PNML (PetriObjModelPaint and others)"), &["pnml", "xml"])
            .add_filter("Petri Illustrator (JSON)", &["json"])
            .pick_file()
        else {
            return;
        };
        self.open_path(path);
    }

    /// Reads a net from `path` (PNML or native JSON, by its extension), with warnings.
    pub(crate) fn read_file(path: &Path) -> Result<(Net, Vec<String>), String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        if is_pnml(path) {
            petri_io::from_pnml(&text)
                .map(|i| (i.net, i.warnings))
                .map_err(|e| e.to_string())
        } else {
            petri_io::from_json(&text)
                .map(|net| (net, Vec::new()))
                .map_err(|e| e.to_string())
        }
    }

    /// Opens `path` in place of the net: warnings, or why it could not.
    pub(crate) fn open_file(&mut self, path: PathBuf) -> Result<Vec<String>, String> {
        let (net, mut warnings) = Self::read_file(&path)?;
        if let Err(e) = net.validate(&self.registry) {
            warnings.push(format!("the net is not valid: {e}"));
        }
        self.remember(&path);
        self.load(net, Some(path));
        Ok(warnings)
    }

    /// The file the net was opened from or saved to.
    pub(crate) fn file(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether the net differs from its file.
    pub(crate) fn unsaved(&self) -> bool {
        self.dirty()
    }

    fn open_path(&mut self, path: PathBuf) {
        let result = Self::read_file(&path);
        match result {
            Ok((net, warnings)) => {
                let invalid = net.validate(&self.registry).err();
                self.remember(&path);
                self.load(net, Some(path.clone()));
                match (invalid, warnings.as_slice()) {
                    (Some(e), _) => self.error(trf!(
                        "Opened {a}, but: {e}",
                        a = path.display(),
                        e = crate::i18n::problem(&e)
                    )),
                    (None, []) => self.info(trf!("Opened {a}.", a = path.display())),
                    (None, warnings) => {
                        self.info(trf!(
                            "Opened {a}. {b}",
                            a = path.display(),
                            b = warnings
                                .iter()
                                .map(crate::i18n::problem)
                                .collect::<Vec<_>>()
                                .join(" ")
                        ));
                    }
                }
            }
            Err(e) => {
                if !path.exists() {
                    // Moved or deleted: no use keeping it in the list.
                    self.recent.retain(|p| p != &path);
                }
                self.error(trf!(
                    "Could not open {a}: {e}",
                    a = path.display(),
                    e = crate::i18n::problem(&e)
                ));
            }
        }
    }

    /// Saves to the current file, asking for one if there is none. Returns whether it saved.
    pub(crate) fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(path) => self.write(path),
            None => self.save_as(),
        }
    }

    pub(crate) fn save_as(&mut self) -> bool {
        let document = self.document();
        let name = if document.name.trim().is_empty() {
            "net".to_owned()
        } else {
            document.name.trim().to_owned()
        };
        // The current file's format is offered first; for a new net, PNML, which keeps
        // everything and opens in PetriObjModelPaint too.
        let pnml = self.path.as_deref().is_none_or(is_pnml);
        let json = ("Petri Illustrator (JSON)", ["json"].as_slice());
        let xml = (
            tr("PNML (PetriObjModelPaint and others)"),
            ["pnml"].as_slice(),
        );
        let (first, second) = if pnml { (xml, json) } else { (json, xml) };
        let extension = first.1[0];
        let Some(path) = rfd::FileDialog::new()
            .add_filter(first.0, first.1)
            .add_filter(second.0, second.1)
            .set_file_name(format!("{name}.{extension}"))
            .save_file()
        else {
            return false;
        };
        self.write(path)
    }

    /// Saves the net to `path`, as PNML for a `.pnml` or `.xml` file, else as native JSON.
    pub(crate) fn save_file(&mut self, path: PathBuf) -> Result<(), String> {
        let document = self.document();
        let text = if is_pnml(&path) {
            Ok(petri_io::to_pnml(&document))
        } else {
            petri_io::to_json(&document).map_err(|e| e.to_string())
        };
        text.and_then(|text| {
            crate::recovery::writing::write(&path, &text).map_err(|e| e.to_string())
        })?;
        self.saved = document;
        self.changed.take();
        self.remember(&path);
        self.path = Some(path);
        self.keep_runs();
        Ok(())
    }

    fn write(&mut self, path: PathBuf) -> bool {
        match self.save_file(path.clone()) {
            Ok(()) => {
                self.info(trf!("Saved {a}.", a = path.display()));
                true
            }
            Err(e) => {
                self.error(trf!(
                    "Could not save {a}: {e}",
                    a = path.display(),
                    e = crate::i18n::problem(&e)
                ));
                false
            }
        }
    }

    /// Runs `action` now, or first asks about unsaved changes.
    /// Whether the window is about to close, or asks what to do first.
    pub(crate) fn closes(&self) -> bool {
        self.allow_close || self.pending.is_some()
    }

    pub(crate) fn request(&mut self, ctx: &egui::Context, action: Pending) {
        if self.dirty() {
            self.pending = Some(action);
        } else {
            self.perform(ctx, action);
        }
    }

    pub(crate) fn perform(&mut self, ctx: &egui::Context, action: Pending) {
        match action {
            Pending::New(new) => self.new_net(&new),
            Pending::Open => self.open(),
            Pending::OpenPath(path) => self.open_path(path),
            Pending::NetOfRuns => self.open_net_of_runs(),
            Pending::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub(super) fn unsaved_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending.clone() else {
            return;
        };
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("unsaved")).show(ctx, |ui| {
            ui.heading(tr("Unsaved changes"));
            ui.label(trf!("Save the changes to “{name}”?", name = self.net.name));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Save")).clicked() {
                    choice = Some(true);
                }
                if ui.button(tr("Don't save")).clicked() {
                    choice = Some(false);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.pending = None;
                }
            });
        });
        if let Some(save) = choice {
            self.pending = None;
            if save {
                self.request_save(ctx, false, Some(action));
            } else {
                self.perform(ctx, action);
            }
        }
    }

    pub(super) fn update_title(&mut self, ctx: &egui::Context) {
        let file = self.path.as_ref().and_then(|p| p.file_name()).map_or_else(
            || {
                let name = self.stash.as_ref().unwrap_or(&self.net).name.trim();
                let name = if name.is_empty() {
                    tr("Untitled")
                } else {
                    name
                };
                name.to_owned()
            },
            |n| n.to_string_lossy().into_owned(),
        );
        let mark = if self.dirty() { "• " } else { "" };
        let title = format!("{mark}{file} – Petri Illustrator");
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}
