//! Fields bound to parameters of the model, written by the parameter's name (`n`) in place of its
//! value (`25`), when the user chose so.

use super::Transform;
use super::node_labels::delay_named;
use crate::app::{App, Mode};
use eframe::egui;
use eframe::egui::{Align2, FontId, Pos2};
use petri_core::{Arc, Delay, PlaceId, Transition};

impl App {
    /// `symbol`, if fields are written by the names of their parameters.
    fn named<'a>(&self, symbol: Option<&'a String>) -> Option<&'a str> {
        symbol.filter(|_| self.parameter_names).map(String::as_str)
    }

    /// The parameter to write in `place` for the tokens it starts with. In a run a place shows
    /// the tokens it holds, and one with coloured tokens their dots.
    pub(super) fn tokens_parameter(&self, place: PlaceId) -> Option<&str> {
        let place = &self.net.places[place.0 as usize];
        let plain = place.coloured.values().all(|&n| n == 0);
        self.named(place.tokens_symbol.as_ref())
            .filter(|_| plain && self.mode == Mode::Edit)
    }

    /// The parameter to write beside `arc` for its weight.
    pub(super) fn weight_parameter<'a>(&self, arc: &'a Arc) -> Option<&'a str> {
        self.named(arc.weight_symbol.as_ref())
    }

    /// The name of `object`, with its count by its parameter: `Cashier ×n`.
    pub(super) fn object_title(&self, object: &petri_core::PetriObject) -> String {
        self.named(object.count_symbol.as_ref())
            .map_or_else(|| object.label(), |name| object.label_with(name))
    }

    /// The delay of `transition` by its parameter: `d = exp(t)`.
    pub(super) fn delay_parameter(&self, transition: &Transition) -> Option<String> {
        let name = self.named(transition.symbols.delay.as_ref())?;
        let law: &Delay = &transition.delay;
        Some(delay_named(&[law], name))
    }

    /// What each unit of the number of a token adds to the delay of `transition`.
    pub(super) fn per_unit(&self, transition: &Transition) -> Option<String> {
        let factor = transition.per_unit.as_ref()?.factor;
        let name = self.named(transition.symbols.per_unit.as_ref());
        Some(name.map_or_else(|| factor.to_string(), str::to_owned))
    }

    /// The priority of `transition` by its parameter.
    pub(super) fn priority_parameter(&self, transition: &Transition) -> Option<String> {
        let name = self.named(transition.symbols.priority.as_ref())?;
        Some(format!("p = {name}"))
    }

    /// The probability of `transition` by its parameter.
    pub(super) fn probability_parameter(&self, transition: &Transition) -> Option<String> {
        let name = self.named(transition.symbols.probability.as_ref())?;
        Some(format!("r = {name}"))
    }
}

/// Writes `name` in the circle of a place, smaller if it would not fit.
pub(super) fn draw_in_place(
    painter: &egui::Painter,
    tf: Transform,
    center: Pos2,
    name: &str,
    ink: egui::Color32,
) {
    let room = tf.scale(crate::geometry::PLACE_RADIUS * 1.7);
    let mut size = tf.scale(13.0).clamp(6.0, 30.0);
    let width = |size| {
        let font = FontId::proportional(size);
        let galley = painter.layout_no_wrap(name.to_owned(), font, ink);
        galley.size().x
    };
    let wide = width(size);
    if wide > room {
        size *= room / wide;
    }
    let font = FontId::proportional(size);
    painter.text(center, Align2::CENTER_CENTER, name, font, ink);
}

#[cfg(test)]
mod tests {
    use crate::app::{App, Mode};
    use crate::diagram::Node;
    use crate::export::Settings;
    use eframe::egui;
    use petri_core::{Delay, Net, PlaceId, Symbol, TransitionId};

    /// A place of `n` tokens, an arc of weight `n` from it, a delay of mean `t`, `n` = 25.
    fn app() -> App {
        let mut net = Net::new("bus");
        net.symbols = vec![
            Symbol {
                name: "n".into(),
                value: 25.0,
            },
            Symbol {
                name: "t".into(),
                value: 0.0,
            },
        ];
        let p = net.add_place("Free", 25);
        let t = net.add_transition("Go", 0);
        net.add_input(p, t, 25, "standard");
        net.places[0].tokens_symbol = Some("n".into());
        net.arcs[0].weight_symbol = Some("n".into());
        net.transitions[0].delay = Delay::Exponential { mean: 0.0 };
        net.transitions[0].symbols.delay = Some("t".into());
        net.transitions[0].symbols.priority = Some("n".into());
        let mut app = App::default();
        app.net = net;
        app
    }

    fn lines(app: &App) -> Vec<String> {
        let lines = app.label_lines(Node::Transition(TransitionId(0)));
        lines.into_iter().map(|(text, _)| text).collect()
    }

    #[test]
    fn bound_fields_are_written_by_name_only_when_asked() {
        let mut app = app();
        assert_eq!(app.weight_parameter(&app.net.arcs[0]), None);
        assert_eq!(app.tokens_parameter(PlaceId(0)), None);
        assert!(!lines(&app).contains(&"d = exp(t)".to_owned()));
        app.parameter_names = true;
        assert_eq!(app.weight_parameter(&app.net.arcs[0]), Some("n"));
        assert_eq!(app.tokens_parameter(PlaceId(0)), Some("n"));
        // A delay of zero too: it is a parameter that may be changed.
        assert_eq!(lines(&app), ["Go", "d = exp(t)", "p = n"]);
        // A field with a number of its own keeps it.
        app.net.arcs[0].weight_symbol = None;
        assert_eq!(app.weight_parameter(&app.net.arcs[0]), None);
    }

    #[test]
    fn an_object_is_called_with_the_parameter_of_its_count() {
        let mut app = app();
        let o = app.net.add_object("Desk", 0);
        (app.net[o].count, app.net[o].count_symbol) = (25, Some("n".into()));
        assert_eq!(app.object_title(&app.net[o]), "Desk ×25");
        app.parameter_names = true;
        assert_eq!(app.object_title(&app.net[o]), "Desk ×n");
    }

    #[test]
    fn a_run_shows_the_tokens_there_are() {
        let mut app = app();
        app.parameter_names = true;
        app.mode = Mode::Simulate;
        assert_eq!(app.tokens_parameter(PlaceId(0)), None);
        assert_eq!(app.weight_parameter(&app.net.arcs[0]), Some("n"));
    }

    #[test]
    fn pictures_follow_the_window_or_their_own_choice() {
        let ctx = egui::Context::default();
        let mut app = app();
        let document = app.net.clone();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for (window, chosen, by_name) in [
                (false, None, false),
                (true, None, true),
                (true, Some(false), false),
                (false, Some(true), true),
            ] {
                app.parameter_names = window;
                let settings = Settings {
                    parameter_names: chosen,
                    ..Settings::default()
                };
                let svg = app.draw_pictures(ui.ctx(), &document, &settings, None)[0].svg(None);
                // In the place and on the arc.
                let of = |text: &str| svg.matches(&format!(">{text}</text>")).count();
                let expected = if by_name { (2, 0) } else { (0, 2) };
                assert_eq!((of("n"), of("25")), expected, "{window} {chosen:?}");
                assert_eq!(app.parameter_names, window);
            }
        });
        output.textures_delta.clear();
    }
}
