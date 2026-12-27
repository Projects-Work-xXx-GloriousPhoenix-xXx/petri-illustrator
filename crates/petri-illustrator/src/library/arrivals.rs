//! Templates on their way into the library, and the question about names it already has.

use eframe::egui::{self, Key, RichText, Vec2};
use petri_core::{Net, Template};

use crate::app::App;
use crate::i18n::{tr, trf};
use crate::templates::rename_template;

/// What to do with a template whose name the library has for another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    Replace,
    /// The new one gets a number after its name.
    KeepBoth,
    Skip,
}

impl Choice {
    const ALL: [Self; 3] = [Self::Replace, Self::KeepBoth, Self::Skip];

    fn title(self) -> &'static str {
        match self {
            Self::Replace => tr("Replace"),
            Self::KeepBoth => tr("Keep both"),
            Self::Skip => tr("Skip"),
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Replace => tr("The new one takes the place of yours"),
            Self::KeepBoth => tr("Yours stays; the new one gets a number after its name"),
            Self::Skip => tr("Yours stays; the new one is not added"),
        }
    }
}

/// Templates to add, and those of them whose names the library has for others.
#[derive(Debug)]
pub(crate) struct Arrivals {
    templates: Vec<Template>,
    pub(crate) clashes: Vec<(String, Choice)>,
}

/// How many templates came to be what.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Done {
    pub(crate) added: usize,
    pub(crate) replaced: usize,
    pub(crate) left: usize,
}

impl Arrivals {
    pub(crate) fn new(library: &[Template], templates: Vec<Template>) -> Self {
        let clashes = (templates.iter())
            .filter(|t| library.iter().any(|l| l.name == t.name && l != *t))
            .map(|t| (t.name.clone(), Choice::KeepBoth))
            .collect();
        Self { templates, clashes }
    }

    pub(crate) fn choose(&mut self, choice: Choice) {
        for clash in &mut self.clashes {
            clash.1 = choice;
        }
    }

    /// Adds the templates to `library` as chosen.
    pub(crate) fn settle(self, library: &mut Vec<Template>) -> Done {
        // In a net of their own, so that those made of a renamed one follow it.
        let mut net = Net::new("");
        net.templates = self.templates;
        let mut skipped = Vec::new();
        for (name, choice) in self.clashes {
            match choice {
                Choice::Replace => {}
                Choice::Skip => skipped.push(name),
                Choice::KeepBoth => {
                    let Some(index) = net.templates.iter().position(|t| t.name == name) else {
                        continue;
                    };
                    let taken = |n: &String| {
                        net.template(n).is_some() || library.iter().any(|t| t.name == *n)
                    };
                    let free = (2..).map(|n| format!("{name} {n}")).find(|n| !taken(n));
                    rename_template(&mut net, index, &free.unwrap_or_default());
                }
            }
        }
        let mut done = Done {
            added: 0,
            replaced: 0,
            left: 0,
        };
        for t in net.templates {
            let there = library.iter_mut().find(|l| l.name == t.name);
            match there {
                Some(l) if skipped.contains(&t.name) || *l == t => done.left += 1,
                Some(l) => {
                    *l = t;
                    done.replaced += 1;
                }
                None => {
                    library.push(t);
                    done.added += 1;
                }
            }
        }
        done
    }
}

const WIDTH: f32 = 480.0;

fn choices(ui: &mut egui::Ui, chosen: Option<Choice>) -> Option<Choice> {
    let mut picked = None;
    // The row is filled from the right.
    for choice in Choice::ALL.into_iter().rev() {
        let button = ui
            .selectable_label(chosen == Some(choice), choice.title())
            .on_hover_text(choice.hint());
        if button.clicked() {
            picked = Some(choice);
        }
    }
    picked
}

fn row(ui: &mut egui::Ui, height: f32, content: impl FnOnce(&mut egui::Ui)) {
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(Vec2::new(WIDTH, height), layout, content);
}

impl App {
    pub(super) fn arrivals_window(&mut self, ctx: &egui::Context) {
        let Some(mut arrivals) = self.library_windows.arrivals.take() else {
            return;
        };
        let (mut add, mut cancel) = (false, false);
        let frame = egui::Frame::popup(&ctx.global_style())
            .inner_margin(20)
            .corner_radius(12);
        let modal = egui::Modal::new(egui::Id::unique("library-arrivals"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                let title = tr("Already in the library");
                ui.label(RichText::new(title).size(18.0).strong());
                ui.add_space(8.0);
                ui.label(tr(
                    "Your library has other templates with these names. What to do with the new \
                     ones?",
                ));
                ui.add_space(8.0);
                if arrivals.clashes.len() > 1 {
                    row(ui, 28.0, |ui| {
                        let first = arrivals.clashes[0].1;
                        let same = arrivals.clashes.iter().all(|c| c.1 == first);
                        if let Some(choice) = choices(ui, same.then_some(first)) {
                            arrivals.choose(choice);
                        }
                        let all = trf!("All {n}", n = arrivals.clashes.len());
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new(all).weak());
                        });
                    });
                    ui.separator();
                }
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for (name, chosen) in &mut arrivals.clashes {
                            row(ui, 28.0, |ui| {
                                if let Some(choice) = choices(ui, Some(*chosen)) {
                                    *chosen = choice;
                                }
                                let rest = egui::Layout::left_to_right(egui::Align::Center);
                                ui.with_layout(rest, |ui| {
                                    let name = RichText::new(name.as_str()).strong();
                                    ui.add(egui::Label::new(name).truncate());
                                });
                            });
                        }
                    });
                ui.add_space(12.0);
                row(ui, crate::new_ui::BUTTON, |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    add = ui
                        .add(crate::new_ui::main_button(ui, tr("Continue")))
                        .clicked()
                        || ui.input(|i| i.key_pressed(Key::Enter));
                    let button =
                        egui::Button::new(tr("Cancel")).min_size(crate::new_ui::BUTTON_SIZE);
                    cancel = ui.add(button).clicked();
                });
            });
        if add {
            self.settle(arrivals);
        } else if !cancel && !modal.should_close() {
            self.library_windows.arrivals = Some(arrivals);
        }
    }
}
