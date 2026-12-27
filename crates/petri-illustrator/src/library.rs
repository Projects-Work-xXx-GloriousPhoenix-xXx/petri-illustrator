//! The library of templates beyond this computer: files of it, and the templates offered online.

mod arrivals;
mod file;
mod online;
mod online_window;
mod picture;

#[cfg(test)]
mod tests;

use std::path::Path;

use eframe::egui;
use petri_core::Template;

use crate::app::App;
use crate::i18n::{problem, tr, trf};
use crate::templates::inner_templates;

pub(crate) use arrivals::{Arrivals, Choice};

/// The site with solved tasks and the templates offered online.
pub(crate) const SITE: &str =
    "https://projects-work-xxx-gloriousphoenix-xxx.github.io/petri-illustrator/";

/// The windows of the library.
#[derive(Debug, Default)]
pub(crate) struct Windows {
    /// Templates that came with names the library has: what to do with them is being asked.
    arrivals: Option<Arrivals>,
    /// The templates offered online, while their window is open.
    online: Option<online::Online>,
}

impl Windows {
    pub(crate) fn open(&self) -> bool {
        self.arrivals.is_some() || self.online.is_some()
    }
}

impl App {
    /// The templates to write for `name` (all for `None`), those a template is made of first.
    fn with_inner(&self, name: Option<&str>) -> Vec<Template> {
        let wanted: Vec<&str> = match name {
            Some(name) => vec![name],
            None => self.library.iter().map(|t| t.name.as_str()).collect(),
        };
        let mut names: Vec<String> = Vec::new();
        for name in wanted {
            for n in (inner_templates(&self.library, name).into_iter())
                .chain(std::iter::once(name.to_owned()))
            {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        names
            .iter()
            .filter_map(|n| self.library.iter().find(|t| t.name == *n).cloned())
            .collect()
    }

    /// Writes template `name` of the library (all of them for `None`) to `path`, with those they
    /// are made of. How many were written.
    pub(crate) fn export_library(
        &mut self,
        ctx: &egui::Context,
        name: Option<&str>,
        path: &Path,
    ) -> Result<usize, String> {
        let templates = self.with_inner(name);
        let pictures = (templates.iter())
            .filter_map(|t| {
                let picture = self.template_picture(ctx, &templates, &t.name, true)?;
                Some((t.name.clone(), picture.svg(Some(egui::Color32::WHITE))))
            })
            .collect();
        let count = templates.len();
        let text = file::write(templates, pictures)?;
        crate::recovery::writing::write(path, &text).map_err(|e| e.to_string())?;
        Ok(count)
    }

    /// The templates of the library file at `path`.
    pub(crate) fn read_library(&self, path: &Path) -> Result<Vec<Template>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        file::read(&text, &self.registry)
    }

    /// Asks where to, and writes template `name` of the library, or all of them.
    pub(crate) fn ask_export_library(&mut self, ctx: &egui::Context, name: Option<&str>) {
        let suggested = crate::export::file_name(&[name.unwrap_or("library")], "json");
        let Some(path) = rfd::FileDialog::new()
            .add_filter(tr("Library of templates"), &["json"])
            .set_file_name(suggested)
            .save_file()
        else {
            return;
        };
        match self.export_library(ctx, name, &path) {
            Ok(count) => self.info(trf!(
                "Templates written to {a}: {count}.",
                a = path.display(),
                count
            )),
            Err(e) => self.error(trf!(
                "Could not save {a}: {e}",
                a = path.display(),
                e = problem(&e)
            )),
        }
    }

    /// Asks for a library file and takes its templates into the library.
    pub(crate) fn ask_import_library(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(tr("Library of templates"), &["json"])
            .pick_file()
        else {
            return;
        };
        match self.read_library(&path) {
            Ok(templates) => self.take_into_library(templates),
            Err(e) => self.error(trf!(
                "Could not open {a}: {e}",
                a = path.display(),
                e = problem(&e)
            )),
        }
    }

    /// Adds `templates` to the library, first asking about names it has for other templates.
    fn take_into_library(&mut self, templates: Vec<Template>) {
        let arrivals = Arrivals::new(&self.library, templates);
        if arrivals.clashes.is_empty() {
            self.settle(arrivals);
        } else {
            self.library_windows.arrivals = Some(arrivals);
        }
    }

    fn settle(&mut self, arrivals: Arrivals) {
        let done = arrivals.settle(&mut self.library);
        self.info(trf!(
            "Library: {added} added, {replaced} replaced, {left} left as they were.",
            added = done.added,
            replaced = done.replaced,
            left = done.left
        ));
    }

    /// The Library menu of the menu bar.
    pub(crate) fn library_menu(&mut self, ui: &mut egui::Ui) {
        if ui
            .button(tr("Solved tasks"))
            .on_hover_text(trf!("Opens the site: {site}", site = SITE))
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(SITE));
        }
        ui.separator();
        if ui
            .button(tr("Templates online…"))
            .on_hover_text(online_hint())
            .clicked()
        {
            self.open_online(ui.ctx());
        }
        ui.separator();
        if ui
            .button(tr("Import templates…"))
            .on_hover_text(import_hint())
            .clicked()
        {
            self.ask_import_library();
        }
        if ui
            .add_enabled(
                !self.library.is_empty(),
                egui::Button::new(tr("Export templates…")),
            )
            .on_hover_text(export_hint())
            .on_disabled_hover_text(tr("The library is empty"))
            .clicked()
        {
            self.ask_export_library(ui.ctx(), None);
        }
    }

    /// The same as small buttons, over the library's templates in the panel.
    pub(crate) fn library_buttons(&mut self, ui: &mut egui::Ui) {
        use crate::tools_ui::quiet_button;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if quiet_button(ui, true, tr("Online"))
                .on_hover_text(online_hint())
                .clicked()
            {
                self.open_online(ui.ctx());
            }
            ui.label(egui::RichText::new("·").weak());
            if quiet_button(ui, true, tr("Import"))
                .on_hover_text(import_hint())
                .clicked()
            {
                self.ask_import_library();
            }
            ui.label(egui::RichText::new("·").weak());
            if quiet_button(ui, !self.library.is_empty(), tr("Export"))
                .on_hover_text(export_hint())
                .on_disabled_hover_text(tr("The library is empty"))
                .clicked()
            {
                self.ask_export_library(ui.ctx(), None);
            }
        });
    }

    pub(crate) fn library_windows(&mut self, ctx: &egui::Context) {
        self.online_window(ctx);
        self.arrivals_window(ctx);
    }
}

fn online_hint() -> &'static str {
    tr("Ready templates from the site, to add to your library; needs the internet")
}

fn import_hint() -> &'static str {
    tr("Add the templates of a library file to your library")
}

fn export_hint() -> &'static str {
    tr("The whole library as one file; the arrow beside a template writes that one")
}
