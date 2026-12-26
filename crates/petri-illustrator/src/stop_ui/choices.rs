//! What can be chosen in a comparison: the lists of places and transitions, and their colours.

use crate::i18n::{tr, trf};
use crate::token_colours::choose_of_colour;
use crate::tools_ui::{dropdown, field};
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

/// The least a name's box may be made so that both sides of a comparison stand in one line.
const LEAST: f32 = 56.0;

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

    /// How wide the names of the two sides of `test` may be for the row to fit in the panel, cut
    /// if need be; `None` if they would be too short, or there are not two.
    pub(super) fn widths(&self, ui: &egui::Ui, test: &Test) -> Option<[f32; 2]> {
        let sides = [&test.left, test.than.as_ref()?];
        let spacing = ui.spacing();
        let font = egui::TextStyle::Button.resolve(ui.style());
        let around = 2.0 * spacing.button_padding.x + spacing.icon_width + spacing.icon_spacing;
        let whole = sides.map(|side| {
            let ink = egui::Color32::PLACEHOLDER;
            let text = (ui.painter()).layout_no_wrap(self.name(side.what), font.clone(), ink);
            text.size().x.ceil() + around + 2.0
        });
        // The sign, the cross, the dots of colours, and the gaps between them all.
        let dots = (sides.iter())
            .filter(|side| self.by_colour(side.what))
            .count();
        #[allow(clippy::cast_precision_loss)]
        let rest = 44.0 + spacing.interact_size.y + 48.0 * dots as f32 + 4.0 * 4.0;
        share(ui.available_width() - rest, whole)
    }

    /// The left side of a comparison, its name in a box `width` wide, or as wide as
    /// it needs.
    pub(super) fn pick(
        &self,
        ui: &mut egui::Ui,
        salt: egui::Id,
        side: &mut Measure,
        width: Option<f32>,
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
                    ui.selectable_value(&mut side.what, Quantity::Time, tr("Time"));
                    self.nodes(ui, &mut side.what);
                })
                .response
                .on_hover_text(self.name(side.what));
        });
        self.colour(ui, salt, side);
    }

    /// The right side, if it is not a number; while it is one, only the arrow of the list.
    pub(super) fn pick_other(
        &self,
        ui: &mut egui::Ui,
        salt: egui::Id,
        than: &mut Option<Measure>,
        width: Option<f32>,
    ) {
        let now = than.as_ref().map(|side| side.what);
        let mut what = now.unwrap_or_default();
        let mut number = false;
        field(ui, |ui| {
            if let Some(width) = width.filter(|_| now.is_some()) {
                ui.set_max_width(width);
            }
            let list = dropdown(salt).height(LIST).truncate();
            let list = match now {
                Some(what) => list
                    .width(width.unwrap_or(NAME))
                    .selected_text(self.name(what)),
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
        // One just chosen gets its colour in the next frame, when the row has room for it.
        if let Some(side) = than.as_mut().filter(|_| now.is_some()) {
            self.colour(ui, salt, side);
        }
    }
}

/// `room` shared between two boxes that need `whole` to show all: the shorter whole, if it takes
/// no more than half. `None` if too little is left for one.
fn share(room: f32, whole: [f32; 2]) -> Option<[f32; 2]> {
    let [a, b] = whole;
    if a + b <= room {
        return Some(whole);
    }
    let half = room / 2.0;
    let shared = if a <= half {
        [a, room - a]
    } else if b <= half {
        [room - b, b]
    } else {
        [half; 2]
    };
    (half >= LEAST).then_some(shared)
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn two_names_share_a_line_while_they_can_be_read() {
        assert_eq!(share(300.0, [100.0, 150.0]), Some([100.0, 150.0]));
        assert_eq!(share(200.0, [80.0, 150.0]), Some([80.0, 120.0]));
        assert_eq!(share(200.0, [150.0, 80.0]), Some([120.0, 80.0]));
        assert_eq!(share(200.0, [150.0, 150.0]), Some([100.0, 100.0]));
        assert_eq!(share(90.0, [150.0, 40.0]), None);
    }
}
