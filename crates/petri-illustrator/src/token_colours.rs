//! Coloured tokens in the window: the list of the colours of the model, the fields of places,
//! arcs and transitions that are about them, and how the dots are drawn.
//!
//! The colour of a token is seen on dots only; the colours of lines (see [`crate::colors_ui`])
//! are decoration.

mod drawing;
mod fields;
mod placing;
mod ring;
mod switch;
#[cfg(test)]
mod tests;

pub(crate) use drawing::{
    Dot, arc_parts, draw_arc_tokens, draw_place_tokens, paint_dot, with_names,
};
pub(crate) use fields::{
    arc_fields, choose_kind, choose_of_colour, dots_label, place_fields, transition_fields,
};
pub(crate) use placing::{Beside, Taken};

use crate::app::App;
use crate::i18n::{tr, trf};
use eframe::egui::{self, RichText, Vec2};
use petri_core::{Marking, Net, PlaceId, Rgb, TokenColour, TransitionId};

/// What new colours are: apart from each other also for those who tell red from green badly.
const READY: [(&str, Rgb); 8] = [
    ("red", Rgb([0xd5, 0x3e, 0x3e])),
    ("blue", Rgb([0x2f, 0x7f, 0xd6])),
    ("yellow", Rgb([0xe6, 0xb4, 0x22])),
    ("green", Rgb([0x2f, 0x9e, 0x62])),
    ("violet", Rgb([0x8e, 0x5b, 0xc9])),
    ("orange", Rgb([0xe8, 0x7a, 0x1d])),
    ("cyan", Rgb([0x35, 0xb5, 0xc4])),
    ("pink", Rgb([0xd8, 0x6a, 0xa8])),
];

/// The width of the field of a name.
const NAME: f32 = 130.0;

/// A colour the net does not have yet.
fn next_colour(net: &Net) -> TokenColour {
    let free = READY.iter().find(|(name, _)| net.colour(name).is_none());
    if let Some(&(name, color)) = free {
        return TokenColour {
            name: name.to_owned(),
            color,
        };
    }
    let name = (1..)
        .map(|i| format!("colour {i}"))
        .find(|name| net.colour(name).is_none())
        .unwrap_or_default();
    TokenColour {
        name,
        color: READY[net.colours.len() % READY.len()].1,
    }
}

/// How many places, transitions and arcs of the net and its templates are about the colour.
fn uses(net: &Net, name: &str) -> usize {
    let own = (net.places.iter())
        .filter(|p| p.coloured.contains_key(name))
        .count()
        + (net.transitions.iter())
            .filter(|t| t.by_colour.contains_key(name))
            .count()
        + (net.arcs.iter())
            .filter(|a| a.colours.of.contains_key(name))
            .count();
    own + (net.templates.iter())
        .map(|t| uses(&t.net, name))
        .sum::<usize>()
}

/// The table of the colours of tokens: colour, name, how many elements use it, remove.
pub(crate) fn colours_section(ui: &mut egui::Ui, net: &mut Net) {
    let title = if net.colours.is_empty() {
        tr("Token colours").to_owned()
    } else {
        trf!("Token colours ({a})", a = net.colours.len())
    };
    egui::CollapsingHeader::new(title)
        .id_salt("net-token-colours")
        .default_open(true)
        .show(ui, |ui| {
            ui.label(
                RichText::new(tr(
                    "Kinds of tokens the net tells apart. An arc takes tokens of a colour, or \
                     of any one, which then leave in the colour they came in. The dots show \
                     it; the colours of lines are decoration only.",
                ))
                .weak(),
            );
            let mut remove = None;
            if !net.colours.is_empty() {
                egui::Grid::new("token-colours")
                    .num_columns(4)
                    .min_col_width(0.0)
                    .striped(true)
                    .show(ui, |ui| {
                        for i in 0..net.colours.len() {
                            row(ui, net, i, &mut remove);
                            ui.end_row();
                        }
                    });
            }
            if let Some(name) = remove {
                net.remove_colour(&name);
            }
            if crate::tools_ui::quiet_button(ui, true, tr("＋ colour")).clicked() {
                let colour = next_colour(net);
                net.colours.push(colour);
            }
        });
}

fn row(ui: &mut egui::Ui, net: &mut Net, i: usize, remove: &mut Option<String>) {
    if let Some(color) = crate::colors_ui::swatch_button(ui, net.colours[i].color) {
        net.colours[i].color = color;
    }
    let old = net.colours[i].name.clone();
    // While the name is wrong it is not given to the net: two colours of one name would become one.
    let id = ui.make_persistent_id(("token-colour-name", i));
    let mut name = ui
        .data(|d| d.get_temp::<(String, String)>(id))
        .filter(|(of, _)| *of == old)
        .map_or_else(|| old.clone(), |(_, typed)| typed);
    let clash = |name: &str| {
        name.trim().is_empty()
            || (net.colours.iter().enumerate()).any(|(k, c)| k != i && c.name == name)
    };
    let wrong = clash(&name);
    let edit = egui::TextEdit::singleline(&mut name)
        .desired_width(f32::INFINITY)
        .text_color_opt(wrong.then(|| ui.visuals().error_fg_color));
    let response = crate::tools_ui::field(ui, |ui| {
        // In a grid the field alone would shrink to the width of its column.
        ui.add_sized([NAME, ui.spacing().interact_size.y], edit)
    })
    .on_hover_text(if wrong {
        tr("Give every colour a name of its own")
    } else {
        tr("Renaming keeps the tokens and arcs of it")
    });
    if response.changed() && !clash(&name) {
        net.rename_colour(&old, &name);
        ui.data_mut(|d| d.remove::<(String, String)>(id));
    } else if response.changed() {
        ui.data_mut(|d| d.insert_temp(id, (old.clone(), name)));
    } else if response.lost_focus() {
        ui.data_mut(|d| d.remove::<(String, String)>(id));
    }
    ui.label(uses(net, &net.colours[i].name).to_string())
        .on_hover_text(tr("Places, transitions and arcs it is used in"));
    if crate::tools_ui::quiet_icon(ui, crate::tools_ui::paint_cross, tr("Remove"))
        .on_hover_text(tr("Remove the colour and its tokens"))
        .clicked()
    {
        *remove = Some(net.colours[i].name.clone());
    }
}

/// A dot of the colour and its name.
pub(crate) fn named(ui: &mut egui::Ui, name: &str, color: Option<Rgb>) -> egui::Response {
    ui.horizontal(|ui| {
        let side = ui.spacing().interact_size.y * 0.5;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::hover());
        let ink = ui.visuals().text_color();
        paint_dot(ui.painter(), rect.center(), side * 0.42, color, ink);
        ui.label(name);
    })
    .response
}

/// The name of `kind` of tokens: 0 is a plain one, then the colours.
pub(crate) fn kind_name(colours: &[TokenColour], kind: usize) -> &str {
    match kind.checked_sub(1) {
        None => tr("plain"),
        Some(k) => colours.get(k).map_or("?", |c| c.name.as_str()),
    }
}

/// The colour of the dots of `kind`; none for the plain ones.
pub(crate) fn kind_color(colours: &[TokenColour], kind: usize) -> Option<Rgb> {
    colours.get(kind.checked_sub(1)?).map(|c| c.color)
}

impl App {
    /// The colours tokens may have: the net's, or while a template is edited, those of the net it
    /// belongs to.
    pub(crate) fn token_colours(&self) -> &[TokenColour] {
        match (&self.tab, &self.stash) {
            (Some(_), Some(document)) => &document.colours,
            _ => &self.net.colours,
        }
    }

    /// The tokens `place` starts with, by colour.
    pub(crate) fn starting_dots(&self, place: PlaceId) -> Vec<Dot> {
        let place = &self.net[place];
        let colours = self.token_colours();
        let mut dots = vec![Dot {
            color: None,
            tokens: place.initial_tokens,
        }];
        let coloured = drawing::in_order(&place.coloured, colours).into_iter();
        dots.extend(coloured.map(|(color, tokens)| Dot {
            color: Some(color),
            tokens,
        }));
        dots
    }

    /// The names of the colours of the tokens `place` starts with, if some are coloured.
    pub(crate) fn tokens_named(&self, place: PlaceId) -> Option<String> {
        let place = &self.net[place];
        let mut coloured: Vec<(&String, &u64)> =
            (place.coloured.iter()).filter(|(_, n)| **n > 0).collect();
        if coloured.is_empty() {
            return None;
        }
        let colours = self.token_colours();
        coloured.sort_by_key(|(name, _)| colours.iter().position(|c| c.name == **name));
        let plain = (place.initial_tokens > 0).then(|| (tr("plain"), place.initial_tokens));
        let all = (plain.into_iter()).chain(coloured.iter().map(|(name, n)| (name.as_str(), **n)));
        let named: Vec<String> = all.map(|(name, n)| format!("{n} {name}")).collect();
        Some(named.join(", "))
    }

    /// The firings of `t` in progress in the run, by the colour of their tokens.
    pub(crate) fn firing_dots(&self, t: TransitionId) -> Vec<Dot> {
        (self.sim.firing_kinds(t).into_iter())
            .map(|(kind, firings)| Dot {
                color: kind.and_then(|kind| kind_color(&self.net.colours, kind)),
                tokens: firings as u64,
            })
            .collect()
    }

    /// The tokens of `place` in a marking of a run or of the token game, by colour.
    pub(crate) fn dots_in(&self, marking: &Marking, place: PlaceId) -> Vec<Dot> {
        let places = self.net.places.len();
        let kinds = if self.net.has_coloured_tokens() {
            self.net.colours.len() + 1
        } else {
            0
        };
        let of: Option<Vec<Dot>> = (0..kinds)
            .map(|kind| {
                Some(Dot {
                    color: kind_color(&self.net.colours, kind),
                    tokens: marking.of_kind(place, kind, places)?,
                })
            })
            .collect();
        of.filter(|dots| !dots.is_empty()).unwrap_or_else(|| {
            vec![Dot {
                color: None,
                tokens: marking.get(place).unwrap_or(0),
            }]
        })
    }
}
