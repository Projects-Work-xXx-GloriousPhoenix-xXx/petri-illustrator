//! Modes, and firing transitions by hand.

use super::{App, Mode};
use crate::diagram;
use crate::i18n::{tr, trf};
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
            if let Err(e) = self.net.validate(&self.registry) {
                self.error(trf!("Cannot start: {e}", e = crate::i18n::problem(&e)));
                return;
            }
            self.sim.reset();
            self.marking = self.net.initial_marking();
            self.fired = 0;
            self.drag = None;
            self.arc_from = None;
            self.status = None;
        }
        self.mode = mode;
    }

    /// Transitions enabled in the current marking, most preferred first.
    pub(crate) fn enabled(&self) -> Vec<TransitionId> {
        petri_sim::enabled_by_preference(&self.net, &self.marking, &self.registry)
            .unwrap_or_default()
    }

    pub(crate) fn fire(&mut self, t: TransitionId) {
        let name = self.net.transitions[t.0 as usize].name.clone();
        match self.net.fire(t, &mut self.marking, &self.registry) {
            Ok(()) => {
                self.fired += 1;
                self.info(trf!("Fired {name}.", name));
            }
            Err(e) => self.error(format!("{name}: {e}")),
        }
    }

    pub(super) fn step(&mut self) {
        match self.enabled().first() {
            Some(&t) => self.fire(t),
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
            for (i, (place, tokens)) in self
                .net
                .places
                .iter()
                .zip(self.marking.as_slice())
                .enumerate()
            {
                if place.reference.is_some() {
                    continue;
                }
                ui.label(self.net.qualified_place_name(diagram::place_id(i)));
                ui.label(tokens.to_string());
                ui.end_row();
            }
        });
        ui.separator();
        ui.heading(tr("Enabled"));
        let enabled = self.enabled();
        if enabled.is_empty() {
            ui.label(RichText::new(tr("None: the net is dead.")).weak());
        }
        let mut fire = None;
        for (rank, &t) in enabled.iter().enumerate() {
            let transition = &self.net.transitions[t.0 as usize];
            let dynamic = self
                .net
                .dynamic_priority(t, &self.marking, &self.registry)
                .unwrap_or(0);
            let text = trf!(
                "{a}. {b}  (object {c}, dynamic {dynamic}, static {priority})",
                a = rank + 1,
                b = self.net.qualified_transition_name(t),
                c = self.net.object_priority(t),
                dynamic,
                priority = transition.priority
            );
            if ui
                .button(text)
                .on_hover_text(tr("Fire this transition"))
                .clicked()
            {
                fire = Some(t);
            }
        }
        if let Some(t) = fire {
            self.fire(t);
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
