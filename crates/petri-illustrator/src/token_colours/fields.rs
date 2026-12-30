//! The fields of a place, an arc and a transition that are about coloured tokens. They are shown
//! when the model has colours.

use super::{Dot, named, paint_dot};
use crate::i18n::tr;
use crate::properties_ui;
use eframe::egui::{self, Color32, RichText, Vec2};
use petri_core::{Arc, ArcColours, OfColour, Place, Rgb, TokenColour, Transition};

/// The rows of the tokens of each colour a place starts with.
pub(crate) fn place_fields(ui: &mut egui::Ui, place: &mut Place, colours: &[TokenColour]) {
    for colour in colours {
        named(ui, &colour.name, Some(colour.color));
        let mut tokens = place.coloured.get(&colour.name).copied().unwrap_or(0);
        let field = egui::DragValue::new(&mut tokens)
            .speed(0.1)
            .range(0..=u64::MAX);
        let hint = tr("Tokens of this colour at the start, besides the plain ones");
        if (crate::tools_ui::count(ui, 0.0, field).on_hover_text(hint)).changed() {
            if tokens == 0 {
                place.coloured.remove(&colour.name);
            } else {
                place.coloured.insert(colour.name.clone(), tokens);
            }
        }
        ui.end_row();
    }
}

/// Which tokens an arc is about, as the list offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Of {
    Plain,
    Any,
    One(String),
    /// Parts of several colours, each with its number.
    Several,
}

pub(super) fn of(arc: &Arc) -> Of {
    let mut one = arc.colours.of.keys();
    match (arc.colours.any, one.len(), arc.weight) {
        (false, 0, _) => Of::Plain,
        (true, 0, _) => Of::Any,
        (false, 1, 0) => one.next().map_or(Of::Several, |name| Of::One(name.clone())),
        _ => Of::Several,
    }
}

/// Makes the arc one of `wanted` tokens, as many as it was of.
pub(super) fn set_of(arc: &mut Arc, wanted: &Of, colours: &[TokenColour]) {
    let weight = (Some(arc.weight).filter(|&w| w != 0))
        .or_else(|| arc.colours.of.values().next().copied())
        .unwrap_or(1);
    let mut new = ArcColours::default();
    match wanted {
        Of::Plain => arc.weight = weight,
        Of::Any => {
            arc.weight = weight;
            new.any = true;
        }
        Of::One(name) => {
            arc.weight = 0;
            // The weight that was bound is no longer there.
            arc.weight_symbol = None;
            new.of.insert(name.clone(), weight);
        }
        Of::Several => {
            new = arc.colours.clone();
            if std::mem::take(&mut new.any) && new.of.is_empty() {
                // Those of the list only: a token of any colour besides them is not meant.
                arc.weight = 0;
                arc.weight_symbol = None;
                let first = colours.iter().take(1);
                new.of.extend(first.map(|c| (c.name.clone(), weight)));
            }
            let more = colours.iter().find(|c| !new.of.contains_key(&c.name));
            if let Some(colour) = more {
                new.of.insert(colour.name.clone(), 1);
            }
        }
    }
    arc.colours = new;
}

/// The rows that say which tokens an arc is about. Whether the weight above them is of plain
/// tokens or of any is said by the list.
pub(crate) fn arc_fields(ui: &mut egui::Ui, arc: &mut Arc, colours: &[TokenColour], signed: bool) {
    if colours.is_empty() {
        return;
    }
    let now = of(arc);
    let ink = ui.visuals().text_color();
    let all: Vec<Rgb> = colours.iter().map(|c| c.color).collect();
    let text = |of: &Of| match of {
        Of::Plain => tr("Plain tokens").to_owned(),
        Of::Any => tr("Any colour").to_owned(),
        Of::One(name) => name.clone(),
        Of::Several => tr("Several colours").to_owned(),
    };
    ui.label(tr("Which tokens")).on_hover_text(tr(
        "Of any colour: the transition takes tokens of one colour, the same by \
         all such arcs, and puts tokens of that colour out by its arcs of any colour. An arc \
         that only tests a place counts all colours together.",
    ));
    let mut wanted = None;
    crate::tools_ui::field(ui, |ui| {
        crate::tools_ui::dropdown("arc-tokens-of")
            .selected_text(text(&now))
            .show_ui(ui, |ui| {
                let mut options = vec![Of::Plain, Of::Any];
                options.extend(colours.iter().map(|c| Of::One(c.name.clone())));
                if colours.len() > 1 || now == Of::Several {
                    options.push(Of::Several);
                }
                for option in options {
                    let chosen = option == now;
                    if option_row(ui, chosen, &text(&option), |p, at, r| match &option {
                        Of::Plain => paint_dot(p, at, r, None, ink),
                        Of::Any => super::drawing::paint_any(p, at, r, &all, ink),
                        Of::One(name) => {
                            paint_dot(p, at, r, Some(super::drawing::color_of(colours, name)), ink);
                        }
                        Of::Several => {}
                    }) && !chosen
                    {
                        wanted = Some(option);
                    }
                }
            });
    });
    ui.end_row();
    if let Some(wanted) = wanted {
        set_of(arc, &wanted, colours);
    }
    if matches!(of(arc), Of::Plain | Of::Any) {
        return;
    }
    // One colour: its number; several: a number for each, 0 for none.
    let several = of(arc) == Of::Several;
    let first_only = arc.weight == 0 && arc.colours.of.len() == 1;
    for colour in colours {
        let old = arc.colours.of.get(&colour.name).copied();
        if !several && old.is_none() {
            continue;
        }
        named(ui, &colour.name, Some(colour.color));
        let mut weight = old.unwrap_or(0);
        let least = match (signed, first_only) {
            (true, _) => i64::MIN,
            (false, true) => 1,
            (false, false) => 0,
        };
        let field = egui::DragValue::new(&mut weight)
            .speed(0.1)
            .range(least..=i64::MAX);
        if crate::tools_ui::number(ui, 0.0, field).changed() {
            if weight != 0 {
                arc.colours.of.insert(colour.name.clone(), weight);
            } else if !first_only {
                arc.colours.of.remove(&colour.name);
            }
        }
        ui.end_row();
    }
}

/// Of which colour the tokens (or firings) a condition counts are: a dropdown as small as a dot.
pub(crate) fn choose_of_colour(
    ui: &mut egui::Ui,
    salt: egui::Id,
    now: &mut OfColour,
    colours: &[TokenColour],
) {
    let ink = ui.visuals().text_color();
    let all: Vec<Rgb> = colours.iter().map(|c| c.color).collect();
    let paint = |p: &egui::Painter, at, r, of: &OfColour| match of {
        OfColour::All => super::drawing::paint_any(p, at, r, &all, ink),
        OfColour::Plain => paint_dot(p, at, r, None, ink),
        OfColour::Colour(name) => {
            paint_dot(p, at, r, Some(super::drawing::color_of(colours, name)), ink);
        }
    };
    let text = |of: &OfColour| match of {
        OfColour::All => tr("All colours together").to_owned(),
        OfColour::Plain => tr("Plain tokens").to_owned(),
        OfColour::Colour(name) => name.clone(),
    };
    let mut wanted = None;
    let shown = crate::tools_ui::field(ui, |ui| {
        crate::tools_ui::dropdown(salt)
            .width(42.0)
            .selected_text(" ")
            .show_ui(ui, |ui| {
                let mut options = vec![OfColour::All, OfColour::Plain];
                options.extend(colours.iter().map(|c| OfColour::Colour(c.name.clone())));
                for option in options {
                    let chosen = option == *now;
                    if option_row(ui, chosen, &text(&option), |p, at, r| {
                        paint(p, at, r, &option);
                    }) {
                        wanted = Some(option);
                    }
                }
            })
            .response
    });
    let at = shown.rect.left_center() + Vec2::new(12.0, 0.0);
    paint(ui.painter(), at, 5.0, now);
    shown.on_hover_text(text(now));
    if let Some(wanted) = wanted {
        *now = wanted;
    }
}

/// Tokens of which kind count: all (`None`), the plain ones (0) or those of a colour; a dropdown
/// with the dot and the name.
pub(crate) fn choose_kind(
    ui: &mut egui::Ui,
    salt: egui::Id,
    now: &mut Option<usize>,
    colours: &[TokenColour],
) {
    let ink = ui.visuals().text_color();
    let all: Vec<Rgb> = colours.iter().map(|c| c.color).collect();
    let paint = |p: &egui::Painter, at, r, kind: Option<usize>| match kind {
        None => super::drawing::paint_any(p, at, r, &all, ink),
        Some(k) => paint_dot(p, at, r, super::kind_color(colours, k), ink),
    };
    let text = |kind: Option<usize>| {
        kind.map_or(tr("all colours"), |k| super::kind_name(colours, k))
            .to_owned()
    };
    let shown = crate::tools_ui::field(ui, |ui| {
        crate::tools_ui::dropdown(salt)
            .width(120.0)
            .height(360.0)
            // Room for the dot, which is painted over it.
            .selected_text(format!("\u{2003}\u{2002}{}", text(*now)))
            .show_ui(ui, |ui| {
                for kind in std::iter::once(None).chain((0..=colours.len()).map(Some)) {
                    if option_row(ui, kind == *now, &text(kind), |p, at, r| {
                        paint(p, at, r, kind);
                    }) {
                        *now = kind;
                    }
                }
            })
            .response
    });
    let at = shown.rect.left_center() + Vec2::new(14.0, 0.0);
    paint(ui.painter(), at, 5.0, *now);
}

/// A row of a list with a dot before the text.
fn option_row(
    ui: &mut egui::Ui,
    chosen: bool,
    text: &str,
    paint: impl FnOnce(&egui::Painter, egui::Pos2, f32),
) -> bool {
    let icon = egui::IdSalt::new("token-colour-dot");
    let layout = egui::Button::new((
        egui::Atom::custom(icon, Vec2::splat(12.0)),
        egui::Atom::from(text),
    ))
    .selected(chosen)
    .fill(if chosen {
        ui.visuals().selection.bg_fill
    } else {
        Color32::TRANSPARENT
    })
    .atom_ui(ui);
    if let Some(rect) = layout.rect(icon) {
        paint(ui.painter(), rect.center(), 5.0);
    }
    layout.response.clicked()
}

/// The delay and the priority a transition has for tokens of a colour.
pub(crate) fn transition_fields(
    ui: &mut egui::Ui,
    transition: &mut Transition,
    colours: &[TokenColour],
) {
    properties_ui::title(ui, tr("By colour"));
    ui.label(
        RichText::new(tr(
            "For a colour without values of its own, and for plain tokens, those above hold.",
        ))
        .weak()
        .small(),
    );
    for colour in colours {
        let mut values = (transition.by_colour.get(&colour.name).cloned()).unwrap_or_default();
        let before = values.clone();
        ui.push_id(("by-colour", &colour.name), |ui| {
            named(ui, &colour.name, Some(colour.color));
            egui::Grid::new("values")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    let mut own = values.delay.is_some();
                    if crate::tools_ui::check(ui, &mut own, tr("Delay")).changed() {
                        values.delay = own.then(|| transition.delay.clone());
                    }
                    if let Some(delay) = &mut values.delay {
                        crate::simulate::delay_editor(ui, delay, &transition.delay);
                    } else {
                        ui.weak(crate::canvas::delay_text(&transition.delay));
                    }
                    ui.end_row();
                    let mut own = values.priority.is_some();
                    if crate::tools_ui::check(ui, &mut own, tr("Priority")).changed() {
                        values.priority = own.then_some(transition.priority);
                    }
                    if let Some(priority) = &mut values.priority {
                        #[allow(clippy::cast_precision_loss)]
                        let usual = transition.priority as f64;
                        crate::tools_ui::number(
                            ui,
                            usual,
                            egui::DragValue::new(priority).speed(0.1),
                        );
                    } else {
                        ui.weak(transition.priority.to_string());
                    }
                    ui.end_row();
                });
        });
        if values != before {
            if values.is_empty() {
                transition.by_colour.remove(&colour.name);
            } else {
                transition.by_colour.insert(colour.name.clone(), values);
            }
        }
    }
}

/// `3 (2 red, 1 blue)`: a number of tokens with what it is made of, if there are colours.
pub(crate) fn dots_label(ui: &mut egui::Ui, dots: &[Dot]) {
    let total = dots.iter().fold(0_u64, |a, d| a.saturating_add(d.tokens));
    let coloured = dots.iter().any(|d| d.color.is_some() && d.tokens > 0);
    if !coloured {
        ui.label(total.to_string());
        return;
    }
    ui.horizontal(|ui| {
        ui.label(total.to_string());
        for dot in dots.iter().filter(|d| d.tokens > 0) {
            ui.spacing_mut().item_spacing.x = 4.0;
            named(ui, &dot.tokens.to_string(), dot.color);
        }
    });
}
