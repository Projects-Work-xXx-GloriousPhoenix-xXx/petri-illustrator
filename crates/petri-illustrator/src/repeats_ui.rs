//! The panel of the parts of the net that repeat (see [`crate::repeats`]): which of them become
//! Petri objects, and their frames over the net.

use eframe::egui::{self, Align2, FontId, RichText, Stroke, StrokeKind};
use petri_core::{Net, ObjectId};

use crate::app::{App, Mode};
use crate::canvas::{Palette, Transform};
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use crate::labels::Label;
use crate::repeats::{self, Found, Problem};

/// The parts found, while the user chooses among them.
#[derive(Debug)]
pub(crate) struct Repeats {
    found: Found,
    ticks: Vec<bool>,
    name: String,
    /// The net they were found in, to find them again when it changes.
    net: Net,
    outside: Vec<bool>,
    /// Whether a place of theirs is used by more than one of them, or by the rest of the net.
    shares: bool,
    varying: Vec<String>,
    /// The part the pointer is over in the panel.
    hovered: Option<usize>,
}

impl Repeats {
    fn new(net: &Net, found: Found, ticks: Vec<bool>, name: String) -> Self {
        let mut repeats = Self {
            found,
            ticks,
            name,
            net: net.clone(),
            outside: Vec::new(),
            shares: false,
            varying: Vec::new(),
            hovered: None,
        };
        repeats.refresh();
        repeats
    }

    fn refresh(&mut self) {
        self.outside = self.found.outside();
        self.shares = self.found.shares(&self.net, &self.ticks);
        self.varying = self.found.varying_names(&self.net, &self.ticks);
    }

    /// The same search in `net`, which changed: with the ticks and the name. `None` if the sample
    /// is no more.
    fn again(&self, net: &Net) -> Option<Self> {
        // With a node gone, the others may have other ids.
        let count = |n: &Net| (n.places.len(), n.transitions.len(), n.objects.len());
        if count(net) != count(&self.net) {
            return None;
        }
        let nodes = self.found.selected();
        let found = repeats::find(net, &nodes).ok()?;
        let ticks = (found.parts.iter())
            .map(|p| {
                let old = self.found.parts.iter().position(|q| q == p);
                old.is_none_or(|i| self.ticks[i])
            })
            .collect();
        Some(Self::new(net, found, ticks, self.name.clone()))
    }

    fn count(&self) -> usize {
        self.ticks.iter().filter(|t| **t).count()
    }
}

/// What Find repeats does.
pub(crate) fn find_hint() -> &'static str {
    tr("Find the parts of the net built as the selected one, and make Petri objects of them")
}

impl App {
    /// Finds the parts of the net built as the selection, and shows them to choose from.
    pub(crate) fn find_repeats(&mut self) {
        if self.mode != Mode::Edit {
            return;
        }
        if self.tab.is_some() {
            self.info(tr("Open the net first: repeats are looked for there."));
            return;
        }
        if self.copies_drawn() {
            self.say_copies();
            return;
        }
        if (self.selection.iter()).any(|s| matches!(s, Selection::Object(_))) {
            self.error(tr("Select nodes that are in no Petri object yet."));
            return;
        }
        let nodes: Vec<Node> = (self.selection.iter())
            .filter_map(|s| match *s {
                Selection::Node(n) if n.exists(&self.net) => Some(n),
                _ => None,
            })
            .collect();
        if let Some(problem) = (!nodes.is_empty())
            .then(|| self.unfinished_text(&nodes))
            .flatten()
        {
            self.error(trf!(
                "Not a Petri object yet: {problem}.",
                problem = crate::i18n::problem(&problem)
            ));
            return;
        }
        match repeats::find(&self.net, &nodes) {
            Ok(found) => {
                let ticks = vec![true; found.parts.len()];
                let name = tr("Object").to_owned();
                self.repeats = Some(Repeats::new(&self.net, found, ticks, name));
                self.status = None;
            }
            Err(problem) => self.error(match problem {
                Problem::NoTransitions => {
                    tr("Select one part of the net first: its transitions with their places.")
                }
                Problem::InObject => tr("Select nodes that are in no Petri object yet."),
                Problem::Apart => tr("The selected nodes are not connected with each other."),
            }),
        }
    }

    /// Keeps the parts found true to the net, or closes the panel where it has no place.
    pub(crate) fn check_repeats(&mut self) {
        let Some(repeats) = &self.repeats else {
            return;
        };
        if self.mode != Mode::Edit || self.tab.is_some() || self.copies_drawn() {
            self.repeats = None;
        } else if repeats.net != self.net {
            self.repeats = repeats.again(&self.net);
        }
    }

    pub(crate) fn repeats_panel(&mut self, ui: &mut egui::Ui) {
        self.check_repeats();
        let Some(repeats) = &mut self.repeats else {
            return;
        };
        let count = repeats.found.parts.len();
        crate::properties_ui::header(
            ui,
            tr("Repeats"),
            &trf!("{count} the same", count),
            crate::properties_ui::paint_net,
        );
        if count == 1 {
            ui.label(tr("Nothing else in the net is built like this."));
        }
        crate::properties_ui::group(ui, "repeats", tr("General"), |ui| {
            ui.label(tr("Name"));
            crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut repeats.name))
                .on_hover_text(tr(
                    "What the template is called; its objects have a number after it",
                ));
            ui.end_row();
        });
        repeats.hovered = None;
        let mut changed = false;
        egui::ScrollArea::vertical()
            .id_salt("repeats-list")
            .max_height(280.0)
            .show(ui, |ui| {
                for i in 0..count {
                    let names: Vec<&str> = (repeats.found.parts[i].transitions.iter())
                        .map(|t| repeats.net.transitions[t.0 as usize].name.as_str())
                        .collect();
                    let text = format!("{}. {}", i + 1, names.join(", "));
                    let sample = i == repeats.found.sample;
                    let row = ui
                        .add_enabled_ui(!sample, |ui| {
                            crate::tools_ui::check(ui, &mut repeats.ticks[i], &text)
                        })
                        .inner;
                    changed |= row.changed();
                    let row = if sample {
                        row.on_disabled_hover_text(tr("What you selected"))
                    } else {
                        row
                    };
                    if row.contains_pointer() {
                        repeats.hovered = Some(i);
                    }
                }
            });
        if changed {
            repeats.refresh();
        }
        if !repeats.varying.is_empty() {
            ui.label(trf!(
                "Each object has its own: {list}.",
                list = repeats.varying.join(", ")
            ));
        }
        if repeats.shares {
            ui.label(
                RichText::new(tr(
                    "A place in several parts goes into one object; the others, and the rest of \
                     the net, get reference places for it.",
                ))
                .weak(),
            );
        }
        if repeats.outside.contains(&true) {
            ui.label(
                RichText::new(tr(
                    "Places you did not select (dashed) stay outside; the objects get reference \
                     places for them.",
                ))
                .weak(),
            );
        }
        let ticked = repeats.count();
        let mut make = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            make = ui
                .add_enabled(
                    !repeats.name.trim().is_empty(),
                    egui::Button::new(trf!("Make objects ({ticked})", ticked)),
                )
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
        if make {
            self.make_repeats();
        } else if cancel {
            self.repeats = None;
        }
    }

    /// Makes Petri objects of the parts with a tick.
    pub(crate) fn make_repeats(&mut self) {
        self.check_repeats();
        let Some(repeats) = self.repeats.take() else {
            return;
        };
        let name = repeats.name.trim();
        let objects = repeats::convert(&mut self.net, &repeats.found, &repeats.ticks, name);
        let Some(first) = objects.first() else {
            return;
        };
        let template = self.net.objects[first.0 as usize].template.clone();
        self.objects_made(&objects);
        self.info(trf!(
            "{count} objects made, instances of the template {name}. The net works as before.",
            count = objects.len(),
            name = template.unwrap_or_default()
        ));
    }

    fn objects_made(&mut self, objects: &[ObjectId]) {
        self.view_changed();
        self.selection = objects.iter().map(|&o| Selection::Object(o)).collect();
    }

    /// The frames of the parts found, each with its number in the panel's list.
    /// They go around the names (`labels`) of their nodes too.
    pub(crate) fn draw_repeats(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        labels: &[Label],
        palette: &Palette,
    ) {
        let Some(repeats) = &self.repeats else {
            return;
        };
        for (i, part) in repeats.found.parts.iter().enumerate() {
            let on = repeats.ticks[i];
            let hovered = repeats.hovered == Some(i);
            let color = if on { palette.accent } else { palette.weak };
            let bounds = part.bounds(&self.net, &repeats.outside, labels).expand(6.0);
            let rect = egui::Rect::from_min_max(tf.to_screen(bounds.min), tf.to_screen(bounds.max));
            painter.rect(
                rect,
                tf.scale(8.0),
                color.gamma_multiply(if hovered { 0.2 } else { 0.08 }),
                Stroke::new(if hovered { 2.5 } else { 1.5 }, color),
                StrokeKind::Outside,
            );
            painter.text(
                rect.left_top() + egui::vec2(4.0, -3.0),
                Align2::LEFT_BOTTOM,
                (i + 1).to_string(),
                FontId::proportional(tf.scale(14.0).clamp(10.0, 28.0)),
                color,
            );
            // The places that stay outside.
            for (&p, _) in (part.places.iter().zip(&repeats.outside)).filter(|(_, out)| **out && on)
            {
                let circle = Node::Place(p).shape(&self.net).bounds();
                let center = tf.to_screen(circle.center());
                let radius = tf.scale(circle.width() / 2.0 + 6.0);
                let ring: Vec<egui::Pos2> = (0..=48_u8)
                    .map(|k| {
                        let a = f32::from(k) * std::f32::consts::TAU / 48.0;
                        center + radius * egui::Vec2::angled(a)
                    })
                    .collect();
                painter.extend(egui::Shape::dashed_line(
                    &ring,
                    Stroke::new(1.5, color),
                    5.0,
                    4.0,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Pos2, Rect, Vec2};
    use petri_core::View;

    use super::*;
    use crate::repeats::tests::{cashier, meaning, shop};

    /// The canvas and the panel for one frame.
    fn frame(app: &mut App, ctx: &egui::Context) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            egui::Panel::right("side").show(ui, |ui| app.repeats_panel(ui));
            app.canvas(ui);
        });
        output.textures_delta.clear();
    }

    fn searching() -> App {
        let mut app = App::default();
        app.load_new(shop(3));
        app.selection = (cashier(&app.net, 1).into_iter())
            .map(Selection::Node)
            .collect();
        app.find_repeats();
        app
    }

    #[test]
    fn a_plain_net_becomes_objects_of_the_parts_chosen() {
        let ctx = egui::Context::default();
        let mut app = searching();
        assert!(!app.allows_objects(), "only a Petri net so far");
        frame(&mut app, &ctx);
        let repeats = app.repeats.as_mut().expect("three cashiers");
        assert_eq!(repeats.count(), 3);
        repeats.ticks[2] = false;
        let before = meaning(&app.net);
        app.make_repeats();
        assert!(app.repeats.is_none());
        assert_eq!(app.net.view, View::Objects);
        assert_eq!(app.net.objects.len(), 2);
        assert_eq!(app.selection.len(), 2);
        assert_eq!(meaning(&app.net), before);
        assert!(crate::views::overlaps(&app.net).is_empty());
        frame(&mut app, &ctx);
    }

    #[test]
    fn the_search_follows_the_net() {
        let ctx = egui::Context::default();
        let mut app = searching();
        app.repeats.as_mut().unwrap().ticks[1] = false;
        // A move or another number keeps what was chosen.
        app.net.places[0].position[0] -= 10.0;
        frame(&mut app, &ctx);
        assert_eq!(app.repeats.as_ref().unwrap().ticks, [true, false, true]);
        // A part that is built otherwise now is not among them.
        let last = app.net.arcs.len() - 1;
        app.net.arcs.remove(last);
        frame(&mut app, &ctx);
        assert_eq!(app.repeats.as_ref().unwrap().ticks, [true, false]);
        // With nodes gone the sample may be another: the search ends.
        app.net.remove_places(&[petri_core::PlaceId(3)]);
        frame(&mut app, &ctx);
        assert!(app.repeats.is_none());
    }
}
