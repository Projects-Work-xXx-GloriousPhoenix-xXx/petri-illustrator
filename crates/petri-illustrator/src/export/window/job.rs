//! An export that writes its files apart from the window, and how it is going.

use crate::export::Picture;
use crate::export::files::{Settings, write};
use crate::i18n::{tr, trf};
use eframe::egui;
use eframe::egui::Vec2;
use std::path::PathBuf;

/// How an export that runs apart from the window is going.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub(crate) total: usize,
    pub(crate) done: usize,
    /// The file being written.
    pub(crate) current: String,
    /// When it is over: what to tell the user, or the error.
    pub(crate) outcome: Option<Result<String, String>>,
}

/// An export writing its files on a thread of its own: rasterizing at 4× takes a while.
#[derive(Debug)]
pub(crate) struct Job {
    pub(crate) progress: std::sync::Arc<std::sync::Mutex<Progress>>,
}

impl Job {
    pub(crate) fn start(
        ctx: &egui::Context,
        targets: Vec<(PathBuf, Picture)>,
        settings: Settings,
        done: String,
    ) -> Self {
        let progress = std::sync::Arc::new(std::sync::Mutex::new(Progress {
            total: targets.len(),
            ..Progress::default()
        }));
        let (shared, ctx) = (progress.clone(), ctx.clone());
        let set = move |f: &dyn Fn(&mut Progress)| {
            if let Ok(mut p) = shared.lock() {
                f(&mut p);
            }
            ctx.request_repaint();
        };
        std::thread::spawn(move || {
            let result = write(&targets, &settings, |k, path| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                set(&|p| {
                    p.done = k;
                    p.current.clone_from(&name);
                });
            });
            set(&|p| {
                p.done = p.total;
                p.outcome = Some(result.clone().map(|()| done.clone()));
            });
        });
        Self { progress }
    }
}

impl crate::app::App {
    /// The window of an export that is writing its files, and its outcome when it is over.
    pub(super) fn export_progress(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.export_job else {
            return;
        };
        let (total, done, current, outcome) = match job.progress.lock() {
            Ok(mut p) => (p.total, p.done, p.current.clone(), p.outcome.take()),
            Err(_) => (
                1,
                1,
                String::new(),
                Some(Err(tr("the export stopped").to_owned())),
            ),
        };
        if let Some(outcome) = outcome {
            self.export_job = None;
            match outcome {
                Ok(done) => {
                    self.info(done);
                    self.export.open = false;
                }
                Err(e) => self.error(trf!("Could not export: {e}", e = crate::i18n::problem(&e))),
            }
            return;
        }
        egui::Window::new(tr("Exporting"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(320.0);
                #[allow(clippy::cast_precision_loss)]
                let share = done as f32 / total.max(1) as f32;
                ui.add(
                    egui::ProgressBar::new(share)
                        .text(trf!("{done} of {total}", done, total))
                        .animate(true),
                );
                ui.label(egui::RichText::new(trf!("Writing {current}", current)).weak());
            });
    }
}
