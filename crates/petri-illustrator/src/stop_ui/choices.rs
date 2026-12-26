//! What can be chosen in a comparison: the lists of places and transitions, and their colours.

use crate::i18n::{tr, trf};
use crate::token_colours::choose_of_colour;
use crate::tools_ui::{dropdown, field};
use crate::tree_ui::names;
use eframe::egui;
use petri_core::{Direction, Measure, Net, OfColour, PlaceId, Quantity, TokenColour, TransitionId};

/// What can be chosen in a comparison, with what it is called.
pub(super) struct Choices {
    places: Vec<(PlaceId, String)>,
    transitions: Vec<(TransitionId, String)>,
    colours: Vec<TokenColour>,
    /// The transitions that fire with tokens of one colour or another.
    of_colours: Vec<TransitionId>,
}

fn id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

impl Choices {
    pub(super) fn new(net: &Net) -> Self {
        let places: Vec<PlaceId> = (0..net.places.len())
            .filter(|&i| net.places[i].reference.is_none())
            .map(|i| PlaceId(id(i)))
            .collect();
        let place_names = names(
            (places.iter())
                .map(|&p| net.place_name(p).to_owned())
                .collect(),
            (places.iter())
                .map(|&p| net.qualified_place_name(p))
                .collect(),
        );
        let transitions: Vec<TransitionId> = (0..net.transitions.len())
            .map(|i| TransitionId(id(i)))
            .collect();
        let transition_names = names(
            net.transitions.iter().map(|t| t.name.clone()).collect(),
            (transitions.iter())
                .map(|&t| net.qualified_transition_name(t))
                .collect(),
        );
        let of_colours = (net.arcs.iter())
            .filter(|a| a.direction == Direction::Input && a.colours.any)
            .map(|a| a.transition)
            .collect();
        Self {
            colours: net.colours.clone(),
            of_colours,
            places: places.into_iter().zip(place_names).collect(),
            transitions: transitions.into_iter().zip(transition_names).collect(),
        }
    }

    pub(super) fn name(&self, what: Quantity) -> String {
        let place = |p| self.places.iter().find(|(id, _)| *id == p).map(|(_, n)| n);
        let transition = |t| {
            let found = self.transitions.iter().find(|(id, _)| *id == t);
            found.map(|(_, name)| name)
        };
        let found = match what {
            Quantity::Unset => None,
            Quantity::Time => return tr("Time").to_owned(),
            Quantity::Tokens(p) => place(p).cloned(),
            Quantity::Ended(t) => transition(t).map(|name| trf!("{name}: ended", name)),
            Quantity::Firing(t) => transition(t).map(|name| trf!("{name}: in progress", name)),
        };
        found.unwrap_or_else(|| tr("Choose…").to_owned())
    }

    /// Whether `what` may be asked of one colour.
    fn by_colour(&self, what: Quantity) -> bool {
        !self.colours.is_empty()
            && match what {
                Quantity::Tokens(_) => true,
                Quantity::Ended(t) | Quantity::Firing(t) => self.of_colours.contains(&t),
                Quantity::Unset | Quantity::Time => false,
            }
    }

    /// The rows of the list for places and transitions.
    fn nodes(&self, ui: &mut egui::Ui, what: &mut Quantity) {
        // Room for the headings beside the bar that scrolls the list.
        ui.set_min_width(230.0);
        ui.weak(tr("Tokens in a place"));
        for (p, name) in &self.places {
            ui.selectable_value(what, Quantity::Tokens(*p), name);
        }
        if self.transitions.is_empty() {
            return;
        }
        ui.separator();
        ui.weak(tr("Firings in progress"));
        for (t, _) in &self.transitions {
            let of = Quantity::Firing(*t);
            ui.selectable_value(what, of, self.name(of));
        }
        ui.separator();
        ui.weak(tr("Ended firings"));
        for (t, _) in &self.transitions {
            let of = Quantity::Ended(*t);
            ui.selectable_value(what, of, self.name(of));
        }
    }

    fn colour(&self, ui: &mut egui::Ui, salt: egui::Id, side: &mut Measure) {
        if self.by_colour(side.what) {
            choose_of_colour(ui, salt.with("colour"), &mut side.colour, &self.colours);
        } else {
            side.colour = OfColour::All;
        }
    }

    /// The left side of a comparison.
    pub(super) fn pick(&self, ui: &mut egui::Ui, salt: egui::Id, side: &mut Measure) {
        field(ui, |ui| {
            dropdown(salt)
                .width(112.0)
                .height(LIST)
                .truncate()
                .selected_text(self.name(side.what))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut side.what, Quantity::Time, tr("Time"));
                    self.nodes(ui, &mut side.what);
                })
                .response
                .on_hover_text(self.name(side.what));
        });
        self.colour(ui, salt, side);
    }

    /// The right side, if it is not a number; while it is one, only the arrow of the list.
    pub(super) fn pick_other(&self, ui: &mut egui::Ui, salt: egui::Id, than: &mut Option<Measure>) {
        let now = than.as_ref().map(|side| side.what);
        let mut what = now.unwrap_or_default();
        let mut number = false;
        field(ui, |ui| {
            let list = dropdown(salt).height(LIST).truncate();
            let list = match now {
                Some(what) => list.width(112.0).selected_text(self.name(what)),
                None => list.width(16.0).selected_text(""),
            };
            let shown = list.show_ui(ui, |ui| {
                number = ui.selectable_label(now.is_none(), tr("A number")).clicked();
                self.nodes(ui, &mut what);
            });
            shown.response.on_hover_text(match now {
                Some(what) => self.name(what),
                None => tr("Compare with another place or transition, not with a number").into(),
            });
        });
        if number {
            *than = None;
        } else if what != now.unwrap_or_default() {
            than.get_or_insert_default().what = what;
        }
        if let Some(side) = than {
            self.colour(ui, salt, side);
        }
    }
}

/// How high the lists may be.
const LIST: f32 = 360.0;
