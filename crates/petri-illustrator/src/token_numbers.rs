//! Tokens with a number: their fields in the panel, and how they are drawn.

use crate::app::App;
use crate::canvas::Transform;
use crate::chart::short;
use crate::colors_ui::shown;
use crate::i18n::{tr, trf};
use crate::symbols_ui::bound_field;
use crate::token_colours::kind_color;
use crate::tools_ui::{check, dropdown, field, number};
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};
use petri_core::{
    Arc, Delay, Net, NumberSource, Numbers, PerUnit, Place, PlaceId, Rgb, TakenFirst, Transition,
    TransitionId,
};

/// So many tokens with one number, and their colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Numbered {
    pub(crate) tokens: u64,
    pub(crate) number: f64,
    pub(crate) color: Option<Rgb>,
}

/// The places a transition takes tokens with numbers from, with their names.
pub(crate) type Sources = Vec<(PlaceId, String)>;

pub(crate) fn sources(net: &Net, t: TransitionId) -> Sources {
    (net.number_sources(t).into_iter())
        .map(|p| (p, net.qualified_place_name(p)))
        .collect()
}

fn first_name(first: TakenFirst) -> &'static str {
    match first {
        TakenFirst::Arrival => tr("the one that came first"),
        TakenFirst::Smallest => tr("the smallest number"),
        TakenFirst::Largest => tr("the largest number"),
    }
}

/// The numbers in `text`, whatever is between them.
fn parse(text: &str) -> Vec<f64> {
    text.split(|c: char| c.is_whitespace() || c == ';' || c == ',')
        .filter_map(|n| n.parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
        .collect()
}

/// The numbers of the tokens of a place, in its group of fields.
pub(crate) fn place_fields(ui: &mut egui::Ui, place: &mut Place) {
    let hint = tr(
        "Each token has a number of its own: the length of a message, the urgency of an order. \
         It can decide which token is taken first and how long the transition works on it. Its \
         transition may fire whatever the numbers are",
    );
    ui.label(tr("Numbers")).on_hover_text(hint);
    let mut on = place.numbers.is_some();
    if (check(ui, &mut on, tr("each token has one")).on_hover_text(hint)).changed() {
        place.numbers = on.then(Numbers::default);
    }
    ui.end_row();
    let Some(numbers) = &mut place.numbers else {
        return;
    };
    ui.label(tr("Taken first"));
    field(ui, |ui| {
        dropdown("taken-first")
            .selected_text(first_name(numbers.first))
            .show_ui(ui, |ui| {
                for first in [
                    TakenFirst::Arrival,
                    TakenFirst::Smallest,
                    TakenFirst::Largest,
                ] {
                    ui.selectable_value(&mut numbers.first, first, first_name(first));
                }
            });
    });
    ui.end_row();
    let tokens = (place.coloured.values()).fold(place.initial_tokens, |a, n| a.saturating_add(*n));
    if tokens > 0 {
        let hint = tr("The numbers of the tokens at the start, with spaces between them: 5 12 7.5");
        ui.label(tr("At the start")).on_hover_text(hint);
        // What is being typed may not be numbers yet.
        let id = ui.scope_id().with("initial-numbers");
        let written = |numbers: &Numbers| -> String {
            let all: Vec<String> = numbers.initial.iter().map(ToString::to_string).collect();
            all.join(" ")
        };
        let mut text = ui
            .data(|d| d.get_temp::<String>(id))
            .unwrap_or_else(|| written(numbers));
        let response = field(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut text).hint_text("0"))
        });
        if response.changed() {
            numbers.initial = parse(&text);
        }
        if response.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, text));
        } else {
            ui.data_mut(|d| d.remove::<String>(id));
        }
        response.on_hover_text(hint);
        ui.end_row();
    }
}

/// Chooses one of several places a number is from.
fn choose(ui: &mut egui::Ui, salt: &str, of: &mut Option<PlaceId>, now: PlaceId, all: &Sources) {
    let name = |p: PlaceId| (all.iter().find(|(q, _)| *q == p)).map_or("?", |(_, n)| n.as_str());
    field(ui, |ui| {
        dropdown(salt)
            .truncate()
            .selected_text(name(now))
            .show_ui(ui, |ui| {
                for (p, name) in all {
                    if ui.selectable_label(*p == now, name).clicked() {
                        *of = Some(*p);
                    }
                }
            });
    });
}

/// How long each unit of the number takes, in the group of the timing of a transition that takes
/// tokens with numbers.
pub(crate) fn transition_fields(
    ui: &mut egui::Ui,
    transition: &mut Transition,
    names: &[String],
    all: &Sources,
) {
    if all.is_empty() && transition.per_unit.is_none() {
        return;
    }
    let hint = tr(
        "Added to the delay for each unit of the number of the token taken: a message of 500 \
         bytes at 0.01 s each takes 5 s more",
    );
    ui.label(tr("Per unit of number")).on_hover_text(hint);
    let mut factor = transition.per_unit.as_ref().map_or(0.0, |p| p.factor);
    let mut of = transition.per_unit.as_ref().and_then(|p| p.of);
    let symbol = &mut transition.symbols.per_unit;
    bound_field(ui, "t-per-unit", names, symbol, false, |ui| {
        let value = egui::DragValue::new(&mut factor)
            .speed(0.01)
            .range(0.0..=f64::MAX)
            .max_decimals(6);
        number(ui, 0.0, value).on_hover_text(hint);
    });
    ui.end_row();
    let used = factor > 0.0 || symbol.is_some();
    if used && all.len() > 1 {
        let now = of.filter(|p| all.iter().any(|(q, _)| q == p));
        ui.label(tr("Number of"));
        choose(ui, "per-unit-of", &mut of, now.unwrap_or(all[0].0), all);
        ui.end_row();
    }
    transition.per_unit = used.then_some(PerUnit { factor, of });
}

/// Where the number of the tokens that an output arc puts is from.
pub(crate) fn arc_fields(ui: &mut egui::Ui, arc: &mut Arc, all: &Sources) {
    ui.label(tr("Number")).on_hover_text(tr(
        "What number the tokens put have: that of the token taken, or a new one. If several \
         tokens are taken and put, each has its own",
    ));
    let taken = |of: PlaceId| match (all.len(), all.iter().find(|(p, _)| *p == of)) {
        (2.., Some((_, name))) => trf!("of the token from {name}", name),
        _ => tr("of the token taken").to_owned(),
    };
    let chosen = match arc.number {
        Some(NumberSource::Of(p)) => Some(p).filter(|p| all.iter().any(|(q, _)| q == p)),
        _ => None,
    };
    let now = chosen.or(all.first().map(|(p, _)| *p));
    let by_law = matches!(arc.number, Some(NumberSource::Law(_)));
    ui.vertical(|ui| {
        field(ui, |ui| {
            let text = match now {
                _ if by_law => tr("new, by a law").to_owned(),
                Some(p) => taken(p),
                None => tr("none: 0").to_owned(),
            };
            dropdown("arc-number")
                .truncate()
                .selected_text(text)
                .show_ui(ui, |ui| {
                    for (i, (p, _)) in all.iter().enumerate() {
                        let this = !by_law && now == Some(*p);
                        if ui.selectable_label(this, taken(*p)).clicked() {
                            // The first one is the usual one.
                            arc.number = (i > 0).then_some(NumberSource::Of(*p));
                        }
                    }
                    if all.is_empty() && ui.selectable_label(!by_law, tr("none: 0")).clicked() {
                        arc.number = None;
                    }
                    if ui.selectable_label(by_law, tr("new, by a law")).clicked() && !by_law {
                        arc.number = Some(NumberSource::Law(Delay::Constant { value: 1.0 }));
                    }
                });
        });
        if let Some(NumberSource::Law(law)) = &mut arc.number {
            ui.push_id("number-law", |ui| {
                crate::simulate::delay_editor(ui, law, &petri_core::Delay::default())
            });
        }
    });
    ui.end_row();
}

/// The delay `text` of a transition with what the number of the token adds: `d = 2·n`,
/// `d = exp(3) + k·n`.
pub(crate) fn with_number(text: Option<String>, factor: &str) -> String {
    match text {
        Some(text) => format!("{text} + {factor}·n"),
        None => format!("d = {factor}·n"),
    }
}

impl App {
    /// The tokens `place` starts with, in the order they are taken, if they have numbers.
    pub(crate) fn starting_numbers(&self, place: PlaceId) -> Option<Vec<Numbered>> {
        let numbers = self.net[place].numbers.as_ref()?;
        let mut given = numbers.initial.iter().copied();
        let mut all = Vec::new();
        for dot in self.starting_dots(place) {
            let mut left = dot.tokens;
            while left > 0 {
                let (tokens, number) = given.next().map_or((left, 0.0), |n| (1, n));
                left -= tokens;
                all.push(Numbered {
                    tokens,
                    number,
                    color: dot.color,
                });
            }
        }
        match numbers.first {
            TakenFirst::Arrival => {}
            TakenFirst::Smallest => all.sort_by(|a, b| a.number.total_cmp(&b.number)),
            TakenFirst::Largest => all.sort_by(|a, b| b.number.total_cmp(&a.number)),
        }
        Some(all)
    }

    /// The same for the tokens it has in the run, in the copy shown or the one after it.
    pub(crate) fn running_numbers(&self, place: PlaceId, drawn: PlaceId) -> Option<Vec<Numbered>> {
        let next = (self.net.next_copy_of(drawn)).filter(|_| self.net.resolve(drawn) == place);
        let all = self.sim.numbers(&self.net, place, next)?;
        let of = |(tokens, number, kind)| Numbered {
            tokens,
            number,
            color: kind_color(&self.net.colours, kind),
        };
        Some(all.into_iter().map(of).collect())
    }
}

/// The tokens of a place by their numbers, each in a frame, up to three of them; of more, how
/// many there are and the number of the one to be taken next.
pub(crate) fn draw(
    painter: &Painter,
    tf: Transform,
    center: Pos2,
    tokens: &[Numbered],
    ink: Color32,
) {
    let total = tokens.iter().fold(0_u64, |a, t| a.saturating_add(t.tokens));
    let few: Vec<Numbered> = if total <= 3 {
        (tokens.iter())
            .flat_map(|t| (0..t.tokens).map(|_| *t))
            .collect()
    } else {
        tokens.first().copied().into_iter().collect()
    };
    let rows = few.len() + usize::from(total > 3);
    let (size, line) = match rows {
        0 => return,
        1 => (11.0, 0.0),
        2 => (9.5, 13.0),
        _ => (7.5, 10.0),
    };
    #[allow(clippy::cast_precision_loss)]
    let y = |row: usize| (row as f32 - (rows - 1) as f32 / 2.0) * line;
    let mut row = 0;
    if total > 3 {
        let font = FontId::proportional(tf.scale(11.0).clamp(5.0, 26.0));
        let at = center + Vec2::new(0.0, tf.scale(y(0) - 0.5));
        let text = crate::numbers::compact(total);
        painter.text(at, Align2::CENTER_CENTER, text, font, ink);
        row = 1;
    }
    for token in few {
        let at = center + Vec2::new(0.0, tf.scale(y(row)));
        let text = short(token.number);
        #[allow(clippy::cast_precision_loss)]
        let size = size * (5.0 / text.chars().count() as f32).min(1.0);
        let font = FontId::proportional(tf.scale(size).clamp(4.0, 26.0));
        let galley = painter.layout_no_wrap(text.clone(), font.clone(), ink);
        let frame = Rect::from_center_size(
            at,
            Vec2::new(
                (galley.size().x + tf.scale(5.0)).max(tf.scale(line.max(12.0) - 1.0)),
                tf.scale(if rows == 1 { 15.0 } else { line - 1.0 }),
            ),
        );
        let (fill, ink) = match token.color {
            Some(color) => (shown(color), crate::colors_ui::ink_on(color)),
            None => (Color32::TRANSPARENT, ink),
        };
        let round = frame.height() / 2.0;
        painter.rect_filled(frame, round, fill);
        let edge = Stroke::new(tf.scale(0.9), ink);
        painter.rect_stroke(frame, round, edge, StrokeKind::Inside);
        painter.text(at, Align2::CENTER_CENTER, text, font, ink);
        row += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Mode;

    #[test]
    fn numbers_are_typed_with_anything_between_them() {
        assert_eq!(parse("5 12;7.5,  x -1 3"), [5.0, 12.0, 7.5, 3.0]);
    }

    #[test]
    fn a_place_shows_the_numbers_of_its_tokens() {
        let mut app = App::default();
        let p = app.net.add_place("", 4);
        let t = app.net.add_transition("", 0);
        let q = app.net.add_place("", 0);
        app.net.add_input(p, t, 1, "standard");
        app.net.add_output(t, q, 1);
        app.net[p].numbers = Some(Numbers {
            first: TakenFirst::Smallest,
            initial: vec![7.0, 2.5, 4.0],
        });
        app.net[t].per_unit = Some(PerUnit {
            factor: 2.0,
            of: None,
        });
        app.net[t].channels = Some(1);
        let numbers = |all: Vec<Numbered>| all.iter().map(|t| t.number).collect::<Vec<_>>();
        let start = app.starting_numbers(p).unwrap();
        assert_eq!(numbers(start), [0.0, 2.5, 4.0, 7.0]);
        app.set_mode(Mode::Simulate);
        app.sim.step(&app.net, &app.registry).unwrap();
        let now = app.running_numbers(p, p).unwrap();
        assert_eq!(numbers(now), [2.5, 4.0, 7.0]);
        assert_eq!(app.running_numbers(q, q), None);
        assert_eq!(with_number(None, "2"), "d = 2·n");
    }
}
