//! What can be chosen in a comparison: the lists of places and transitions, and their colours.

use crate::i18n::{tr, trf};
use crate::token_colours::choose_of_colour;
use crate::tools_ui::{dropdown, field, list_heading};
use crate::tree_ui::names;
use eframe::egui;
use petri_core::{
    Direction, Measure, Net, OfColour, PlaceId, Quantity, Test, TokenColour, TransitionId,
};

/// What can be chosen in a comparison, with what it is called.
pub(super) struct Choices {
    places: Vec<(PlaceId, String)>,
    transitions: Vec<(TransitionId, String)>,
    colours: Vec<TokenColour>,
    /// The transitions that fire with tokens of one colour or another.
    of_colours: Vec<TransitionId>,
}

/// How high the lists may be.
const LIST: f32 = 360.0;

/// How wide a name's box is at first.
const NAME: f32 = 112.0;

/// The widest it is with another beside it; a longer name is cut and shown under the pointer.
const MOST: f32 = 190.0;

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

    /// Whether all that `test` compares is chosen, and still there.
    pub(super) fn chosen(&self, test: &Test) -> bool {
        let there = |what| match what {
            Quantity::Unset => false,
            Quantity::Time => true,
            Quantity::Tokens(p) => self.places.iter().any(|(id, _)| *id == p),
            Quantity::Ended(t) | Quantity::Firing(t) => {
                self.transitions.iter().any(|(id, _)| *id == t)
            }
        };
        there(test.left.what) && test.than.as_ref().is_none_or(|side| there(side.what))
    }

    /// What `side` looks at, in words.
    pub(super) fn text(&self, side: &Measure) -> String {
        let name = self.name(side.what);
        match &side.colour {
            _ if !self.by_colour(side.what) => name,
            OfColour::All => name,
            OfColour::Plain => format!("{name} ({})", tr("plain")),
            OfColour::Colour(colour) => format!("{name} ({colour})"),
        }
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
        list_heading(ui, tr("Tokens in a place"));
        for (p, name) in &self.places {
            ui.selectable_value(what, Quantity::Tokens(*p), name);
        }
        if self.transitions.is_empty() {
            return;
        }
        ui.separator();
        list_heading(ui, tr("Firings in progress"));
        for (t, _) in &self.transitions {
            let of = Quantity::Firing(*t);
            ui.selectable_value(what, of, self.name(of));
        }
        ui.separator();
        list_heading(ui, tr("Ended firings"));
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

    /// How wide the box of what `side` looks at is where two stand in one line: as wide as the
    /// name needs, up to [`MOST`].
    pub(super) fn width(&self, ui: &egui::Ui, side: &Measure) -> f32 {
        let spacing = ui.spacing();
        let around = 2.0 * spacing.button_padding.x + spacing.icon_width + spacing.icon_spacing;
        let font = egui::TextStyle::Button.resolve(ui.style());
        let ink = egui::Color32::PLACEHOLDER;
        let text = (ui.painter()).layout_no_wrap(self.name(side.what), font, ink);
        (text.size().x.ceil() + around + 2.0).min(MOST)
    }

    /// A side of a comparison, its name in a box `width` wide, or as wide as it needs; `time`:
    /// whether it may be the time.
    pub(super) fn pick(
        &self,
        ui: &mut egui::Ui,
        salt: egui::Id,
        side: &mut Measure,
        width: Option<f32>,
        time: bool,
    ) {
        field(ui, |ui| {
            if let Some(width) = width {
                ui.set_max_width(width);
            }
            dropdown(salt)
                .width(width.unwrap_or(NAME))
                .height(LIST)
                .truncate()
                .selected_text(self.name(side.what))
                .show_ui(ui, |ui| {
                    if time {
                        ui.selectable_value(&mut side.what, Quantity::Time, tr("Time"));
                        ui.separator();
                    }
                    self.nodes(ui, &mut side.what);
                })
                .response
                .on_hover_text(self.name(side.what));
        });
        self.colour(ui, salt, side);
    }
}
