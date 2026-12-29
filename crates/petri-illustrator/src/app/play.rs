//! Modes, and firing transitions by hand.

use super::{App, Mode};
use crate::diagram;
use crate::i18n::{tr, trf};
use crate::token_colours;
use eframe::egui;
use eframe::egui::RichText;
use petri_core::TransitionId;

impl App {
    pub(crate) fn set_mode(&mut self, mode: Mode) {
        if mode == self.mode {
            return;
        }
        if mode != Mode::Edit {
            self.open_tab(None);
            self.leave_sample();
            if let Err(e) = self.net.validate(&self.registry) {
                self.show_sample();
                self.error(trf!("Cannot start: {e}", e = crate::i18n::problem(&e)));
                return;
            }
            self.sim.reset();
            self.restart_game();
            self.drag = None;
            self.arc_from = None;
            self.status = None;
        }
        self.mode = mode;
        if mode == Mode::Edit {
            self.show_sample();
        }
    }

    /// Transitions enabled in the current marking, most preferred first.
    pub(crate) fn enabled(&self) -> Vec<TransitionId> {
        petri_sim::enabled_by_preference(&self.net, &self.marking, &self.registry)
            .unwrap_or_default()
    }

    /// The ways the net may go on now, most preferred first: the enabled transitions, each once for
    /// every colour it may fire with.
    fn choices(&self) -> Vec<petri_sim::Choice> {
        petri_sim::choices(&self.net, &self.marking, &self.registry).unwrap_or_default()
    }

    /// Fires `t`, with the most preferred of the colours it may fire with.
    pub(crate) fn fire(&mut self, t: TransitionId) {
        let kind = (self.choices().iter().find(|c| c.transition == t)).and_then(|c| c.kind);
        self.fire_with(t, kind);
    }

    fn fire_with(&mut self, t: TransitionId, kind: Option<usize>) {
        let name = self.net.transitions[t.0 as usize].name.clone();
        let before = self.marking.clone();
        match petri_sim::fire(&self.net, t, kind, &mut self.marking, &self.registry) {
            Ok(()) => {
                self.fired += 1;
                self.past.push(before);
                self.info(match kind {
                    Some(kind) => {
                        let colour = token_colours::kind_name(&self.net.colours, kind);
                        trf!("Fired {name} with tokens: {colour}.", name, colour)
                    }
                    None => trf!("Fired {name}.", name),
                });
            }
            Err(e) => self.error(format!("{name}: {e}")),
        }
    }

    /// The token game from the initial marking.
    pub(crate) fn restart_game(&mut self) {
        self.marking = petri_sim::initial_marking(&self.net, &self.registry);
        self.fired = 0;
        self.past.clear();
    }

    /// Takes the last firing by hand back.
    pub(super) fn unfire(&mut self) {
        if let Some(before) = self.past.pop() {
            self.marking = before;
            self.fired -= 1;
            self.status = None;
        }
    }

    pub(super) fn step(&mut self) {
        match self.choices().first() {
            Some(c) => self.fire_with(c.transition, c.kind),
            None => self.info(tr(
                "No transition is enabled: the net is dead in this marking.",
            )),
        }
    }

    /// Shows how a simulation call went; `Ok(false)` means nothing was firing any more.
    pub(super) fn report(&mut self, result: Result<bool, petri_sim::SimError>) {
        match result {
            Ok(true) => self.status = None,
            Ok(false) => self.info(tr(
                "Nothing is firing and nothing is enabled: the net is dead.",
            )),
            Err(e) => self.error(trf!(
                "Simulation stopped: {e}",
                e = crate::i18n::problem(&e)
            )),
        }
    }

    pub(super) fn play_properties(&mut self, ui: &mut egui::Ui) {
        if self.net.objects.iter().any(|o| o.count > 1) {
            ui.label(
                RichText::new(tr(
                    "The token game plays one copy of each object; the simulation runs them all.",
                ))
                .weak(),
            );
        }
        ui.heading(tr("Marking"));
        egui::Grid::new("marking").striped(true).show(ui, |ui| {
            for (i, place) in self.net.places.iter().enumerate() {
                if place.reference.is_some() {
                    continue;
                }
                ui.label(self.net.qualified_place_name(diagram::place_id(i)));
                let dots = self.dots_in(&self.marking, diagram::place_id(i));
                token_colours::dots_label(ui, &dots);
                ui.end_row();
            }
        });
        ui.separator();
        ui.heading(tr("Enabled"));
        let enabled = self.choices();
        if enabled.is_empty() {
            ui.label(RichText::new(tr("None: the net is dead.")).weak());
        }
        let mut fire = None;
        for (rank, choice) in enabled.iter().enumerate() {
            let mut name = self.net.qualified_transition_name(choice.transition);
            if let Some(kind) = choice.kind {
                name = format!(
                    "{name}: {}",
                    token_colours::kind_name(&self.net.colours, kind)
                );
            }
            let (object, dynamic, priority) = choice.preference;
            let text = trf!(
                "{a}. {b}  (object {c}, dynamic {dynamic}, static {priority})",
                a = rank + 1,
                b = name,
                c = object,
                dynamic,
                priority
            );
            if ui
                .button(text)
                .on_hover_text(tr("Fire this transition"))
                .clicked()
            {
                fire = Some(*choice);
            }
        }
        if let Some(choice) = fire {
            self.fire_with(choice.transition, choice.kind);
        }
        ui.label(
            RichText::new(tr(
                "Order: the object's priority, dynamic priority, then static priority.",
            ))
            .weak()
            .small(),
        );
    }
}
