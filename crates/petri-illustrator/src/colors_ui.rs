//! Choosing the colours of arcs: a swatch with a window of ready colours and of exact ones (RGB,
//! HEX or HSL), for one arc, or for all arcs into and out of a node.

use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Vec2};
use petri_core::{Direction, Net, PlaceId, Rgb, View};

use crate::app::App;
use crate::diagram::{Node, Selection};
use crate::i18n::tr;
use crate::properties_ui;

/// The ready greys, from dark to light.
const GREYS: [Rgb; 5] = [
    Rgb([0x33, 0x33, 0x33]),
    Rgb([0x59, 0x59, 0x59]),
    Rgb([0x80, 0x80, 0x80]),
    Rgb([0xa6, 0xa6, 0xa6]),
    Rgb([0xcc, 0xcc, 0xcc]),
];
/// The palette: a column per hue, in degrees, a row per lightness.
const HUES: [f32; 12] = [
    0.0, 22.0, 40.0, 54.0, 85.0, 130.0, 165.0, 188.0, 210.0, 232.0, 268.0, 318.0,
];
const LIGHTNESS: [f32; 5] = [0.25, 0.37, 0.5, 0.64, 0.78];
const SATURATION: f32 = 0.78;

/// The side of a swatch, and the room between two.
const SWATCH: f32 = 18.0;
const GAP: f32 = 3.0;

/// How a colour is typed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum System {
    #[default]
    Rgb,
    Hex,
    Hsl,
}

/// The colour on the screen.
pub(crate) fn shown(color: Rgb) -> Color32 {
    let [r, g, b] = color.0;
    Color32::from_rgb(r, g, b)
}

/// Hue in degrees, saturation and lightness from 0 to 1.
fn to_hsl(color: Rgb) -> [f32; 3] {
    let [r, g, b] = color.0.map(|c| f32::from(c) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (lightness, range) = (f32::midpoint(max, min), max - min);
    if range <= 0.0 {
        return [0.0, 0.0, lightness];
    }
    let hue = if r >= max {
        ((g - b) / range).rem_euclid(6.0)
    } else if g >= max {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    let saturation = range / (1.0 - (2.0 * lightness - 1.0).abs());
    [hue * 60.0, saturation.min(1.0), lightness]
}

fn from_hsl([hue, saturation, lightness]: [f32; 3]) -> Rgb {
    let amplitude = saturation * lightness.min(1.0 - lightness);
    let channel = |n: f32| {
        let k = (n + hue / 30.0).rem_euclid(12.0);
        let c = lightness - amplitude * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let c = (c * 255.0).round().clamp(0.0, 255.0) as u8;
        c
    };
    Rgb([channel(0.0), channel(8.0), channel(4.0)])
}

/// The arcs that go into the node (`into`) or out of it. In the view of the net, those of its
/// reference places too, which lie under it there.
pub(crate) fn arcs_at(net: &Net, node: Node, into: bool) -> Vec<usize> {
    let fused = net.view == petri_core::View::Net;
    (net.arcs.iter().enumerate())
        .filter(|(_, a)| match node {
            Node::Place(p) => {
                (a.direction == Direction::Output) == into
                    && (a.place == p || fused && net.resolve(a.place) == net.resolve(p))
            }
            Node::Transition(t) => (a.direction == Direction::Input) == into && a.transition == t,
        })
        .map(|(i, _)| i)
        .collect()
}

/// The reference places whose links go from place `p` or to it, in the views that draw them.
fn links_at(net: &Net, p: PlaceId) -> Vec<PlaceId> {
    if net.view == View::Net {
        return Vec::new();
    }
    (crate::diagram::links(net))
        .filter(|&(from, to)| {
            from == p || to == p || (net.places[from.0 as usize].copy_references).contains(&Some(p))
        })
        .map(|(from, _)| from)
        .collect()
}

/// The colour that all of `colors` are, or `None` if they differ.
fn common(mut colors: impl Iterator<Item = Option<Rgb>>) -> Option<Option<Rgb>> {
    let first = colors.next()?;
    colors.all(|c| c == first).then_some(first)
}

/// A square of `color`, framed if `chosen`.
fn swatch(ui: &mut egui::Ui, color: Rgb, chosen: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
    let name = color.to_string();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::ColorWell, ui.is_enabled(), chosen, &name)
    });
    let edge = if chosen || response.hovered() {
        Stroke::new(2.0, ui.visuals().selection.stroke.color)
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    ui.painter()
        .rect(rect, 3.0, shown(color), edge, StrokeKind::Inside);
    response.on_hover_text(name)
}

/// The colour of lines that have none of their own.
struct Usual {
    ink: Color32,
    hint: &'static str,
}

/// The button of the colour of some lines (`None`: they differ), and its window. Returns the new
/// colour if one was chosen; none is the `usual` one.
fn color_button(
    ui: &mut egui::Ui,
    color: Option<Option<Rgb>>,
    usual: &Usual,
) -> Option<Option<Rgb>> {
    let text = match color {
        None => tr("Different").to_owned(),
        Some(None) => tr("Default").to_owned(),
        Some(Some(c)) => c.to_string(),
    };
    let ink = color.map(|c| c.map_or(usual.ink, shown));
    let icon = egui::IdSalt::new("arc-color-icon");
    let layout = egui::Button::new((
        egui::Atom::custom(icon, Vec2::splat(12.0)),
        egui::Atom::from(text),
    ))
    .atom_ui(ui);
    if let (Some(rect), Some(ink)) = (layout.rect(icon), ink) {
        ui.painter().rect_filled(rect, 2.0, ink);
    }
    let mut new = None;
    egui::Popup::menu(&layout.response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| new = chooser(ui, color, usual.hint));
    new
}

/// The window of a colour button.
fn chooser(ui: &mut egui::Ui, color: Option<Option<Rgb>>, usual: &str) -> Option<Option<Rgb>> {
    let mut new = None;
    let is = |c: Rgb| color == Some(Some(c));
    let caption = |ui: &mut egui::Ui, text: &str| {
        ui.label(RichText::new(text).small().weak());
    };
    // The width of the palette's row.
    ui.set_max_width(12.0 * SWATCH + 11.0 * GAP);
    if ui
        .selectable_label(color == Some(None), tr("Default"))
        .on_hover_text(usual)
        .clicked()
    {
        new = Some(None);
    }
    caption(ui, tr("Greys"));
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        ui.horizontal(|ui| {
            for grey in GREYS {
                if swatch(ui, grey, is(grey)).clicked() {
                    new = Some(Some(grey));
                }
            }
        });
        caption(ui, tr("Palette"));
        for lightness in LIGHTNESS {
            ui.horizontal(|ui| {
                for hue in HUES {
                    let c = from_hsl([hue, SATURATION, lightness]);
                    if swatch(ui, c, is(c)).clicked() {
                        new = Some(Some(c));
                    }
                }
            });
        }
    });
    ui.separator();
    // With no colour yet, the fields start from black.
    let current = color.flatten().unwrap_or(Rgb([0; 3]));
    if let Some(c) = exact(ui, current) {
        new = Some(Some(c));
    }
    new
}

/// A colour by its numbers, in the system chosen. Returns it if it was changed.
fn exact(ui: &mut egui::Ui, color: Rgb) -> Option<Rgb> {
    let id = egui::Id::unique("color-system");
    let mut system: System = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        for (each, name) in [
            (System::Rgb, "RGB"),
            (System::Hex, "HEX"),
            (System::Hsl, "HSL"),
        ] {
            ui.selectable_value(&mut system, each, name);
        }
    });
    ui.data_mut(|d| d.insert_temp(id, system));
    let mut new = None;
    match system {
        System::Rgb => {
            let mut rgb = color.0;
            let mut changed = false;
            for (name, value) in ["R", "G", "B"].into_iter().zip(&mut rgb) {
                changed |= ui
                    .add(egui::Slider::new(value, 0..=255).text(name))
                    .changed();
            }
            if changed {
                new = Some(Rgb(rgb));
            }
        }
        System::Hex => {
            // What is typed stays as typed until the colour changes in another way.
            let id = egui::Id::unique("color-hex");
            let mut text = ui
                .data(|d| d.get_temp::<(Rgb, String)>(id))
                .filter(|(of, _)| *of == color)
                .map_or_else(|| color.to_string(), |(_, text)| text);
            let edit = egui::TextEdit::singleline(&mut text)
                .desired_width(90.0)
                .hint_text("#rrggbb");
            let changed = crate::tools_ui::field(ui, |ui| ui.add(edit)).changed();
            let read: Option<Rgb> = text.parse().ok();
            if changed {
                new = read;
            }
            if read.is_none() {
                ui.label(RichText::new(tr("Six hexadecimal digits: #rrggbb")).weak());
            }
            ui.data_mut(|d| d.insert_temp(id, (new.unwrap_or(color), text)));
        }
        System::Hsl => {
            // The hue of a grey, and what rounding to RGB loses, are kept while it is edited.
            let id = egui::Id::unique("color-hsl");
            let mut hsl = ui
                .data(|d| d.get_temp::<(Rgb, [f32; 3])>(id))
                .filter(|(of, _)| *of == color)
                .map_or_else(|| to_hsl(color), |(_, hsl)| hsl);
            let [mut h, mut s, mut l] = [hsl[0], hsl[1] * 100.0, hsl[2] * 100.0];
            let mut changed = false;
            for (name, value, most, unit) in [
                ("H", &mut h, 360.0, "°"),
                ("S", &mut s, 100.0, "%"),
                ("L", &mut l, 100.0, "%"),
            ] {
                let slider = egui::Slider::new(value, 0.0..=most)
                    .fixed_decimals(0)
                    .suffix(unit)
                    .text(name);
                changed |= ui.add(slider).changed();
            }
            if changed {
                hsl = [h, s / 100.0, l / 100.0];
                new = Some(from_hsl(hsl));
            }
            ui.data_mut(|d| d.insert_temp(id, (new.unwrap_or(color), hsl)));
        }
    }
    new
}

impl App {
    /// Whether the user may colour arc `i`: in a template, not those an instance inside it brings.
    pub(crate) fn may_color(&self, i: usize) -> bool {
        self.tab.is_none() || self.locked_instance(Selection::Arc(i)).is_none()
    }

    fn color_field(&mut self, ui: &mut egui::Ui, arcs: &[usize]) {
        let color = common(arcs.iter().map(|&i| self.net.arcs[i].color));
        let usual = Usual {
            ink: ui.visuals().text_color(),
            hint: tr("The colour of the drawing: black, or light in the dark theme"),
        };
        let new = ui
            .add_enabled_ui(!arcs.is_empty(), |ui| {
                let color = if arcs.is_empty() { Some(None) } else { color };
                color_button(ui, color, &usual)
            })
            .inner;
        if let Some(new) = new {
            for &i in arcs {
                self.net.arcs[i].color = new;
            }
        }
    }

    /// The colour of the links of the reference places `links`, in a group of its own.
    pub(crate) fn link_color(&mut self, ui: &mut egui::Ui, title: &str, links: &[PlaceId]) {
        if links.is_empty() {
            return;
        }
        let color = common((links.iter()).map(|p| self.net.places[p.0 as usize].line.color));
        let usual = Usual {
            ink: ui.visuals().selection.stroke.color,
            hint: tr("The usual colour of links: blue"),
        };
        let mut new = None;
        properties_ui::group(ui, "link-color", title, |ui| {
            ui.label(if links.len() == 1 {
                tr("Line")
            } else {
                tr("All")
            });
            new = color_button(ui, color, &usual);
            ui.end_row();
        });
        if let Some(new) = new {
            for p in links {
                self.net.places[p.0 as usize].line.color = new;
            }
        }
    }

    /// The colour of the links to other objects from a place or to it.
    pub(crate) fn node_link_colors(&mut self, ui: &mut egui::Ui, p: PlaceId) {
        let links = links_at(&self.net, p);
        self.link_color(ui, tr("Colour of links"), &links);
    }

    /// The arcs selected whose looks the user may change.
    pub(crate) fn selected_arcs(&self) -> Vec<usize> {
        (self.selection.iter())
            .filter_map(|s| match *s {
                Selection::Arc(i) if self.may_color(i) => Some(i),
                _ => None,
            })
            .collect()
    }

    /// Which arcs `arcs` are drawn over: the number of their layer, and the ways to the ends.
    fn order_field(&mut self, ui: &mut egui::Ui, arcs: &[usize]) {
        let first = self.net.arcs[arcs[0]].order;
        let same = arcs.iter().all(|&i| self.net.arcs[i].order == first);
        ui.horizontal(|ui| {
            let mut order = first;
            let mut field = egui::DragValue::new(&mut order)
                .speed(0.1)
                .update_while_editing(false);
            if !same {
                field = field.custom_formatter(|_, _| "…".to_owned());
            }
            if crate::tools_ui::number(ui, field).changed() {
                for &i in arcs {
                    self.net.arcs[i].order = order;
                }
            }
            for (over, name, hint) in [
                (true, tr("To front"), tr("Over all the other arcs")),
                (false, tr("To back"), tr("Under all the other arcs")),
            ] {
                if ui.small_button(name).on_hover_text(hint).clicked() {
                    crate::diagram::put_over(&mut self.net.arcs, arcs, over);
                }
            }
        });
    }

    /// The colour and the layer of some arcs, in a group of its own.
    pub(crate) fn arc_color(&mut self, ui: &mut egui::Ui, arcs: &[usize]) {
        let arcs: Vec<usize> = (arcs.iter().copied())
            .filter(|&i| self.may_color(i))
            .collect();
        if arcs.is_empty() {
            return;
        }
        properties_ui::group(ui, "arc-color", tr("Colour"), |ui| {
            ui.label(tr("Line"));
            self.color_field(ui, &arcs);
            ui.end_row();
            ui.label(tr("Layer")).on_hover_text(tr(
                "Where lines cross, the arc of the higher layer is drawn over the other",
            ));
            self.order_field(ui, &arcs);
            ui.end_row();
        });
    }

    /// The colours of the arcs into and out of a node: one for both, or one each.
    pub(crate) fn node_arc_colors(&mut self, ui: &mut egui::Ui, node: Node) {
        let [into, out] = [true, false].map(|into| {
            let mut arcs = arcs_at(&self.net, node, into);
            arcs.retain(|&i| self.may_color(i));
            arcs
        });
        if into.is_empty() && out.is_empty() {
            return;
        }
        properties_ui::group(ui, "node-arc-colors", tr("Colour of arcs"), |ui| {
            if self.arc_colors_apart {
                ui.label(tr("Incoming"));
                ui.push_id("into", |ui| self.color_field(ui, &into));
                ui.end_row();
                ui.label(tr("Outgoing"));
                ui.push_id("out", |ui| self.color_field(ui, &out));
                ui.end_row();
            } else {
                ui.label(tr("All"));
                let all: Vec<usize> = into.iter().chain(&out).copied().collect();
                ui.push_id("all", |ui| self.color_field(ui, &all));
                ui.end_row();
            }
        });
        let mut together = !self.arc_colors_apart;
        ui.checkbox(&mut together, tr("Incoming and outgoing alike"))
            .on_hover_text(tr(
                "Off: a colour for the arcs into this node and another for those out of it",
            ));
        self.arc_colors_apart = !together;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_goes_to_rgb_and_back() {
        for (rgb, hsl) in [
            ([255, 0, 0], [0.0, 1.0, 0.5]),
            ([0, 128, 0], [120.0, 1.0, 0.251]),
            ([0, 0, 255], [240.0, 1.0, 0.5]),
            ([128, 128, 128], [0.0, 0.0, 0.502]),
            ([255, 255, 255], [0.0, 0.0, 1.0]),
        ] {
            let found = to_hsl(Rgb(rgb));
            for (a, b) in found.into_iter().zip(hsl) {
                assert!((a - b).abs() < 0.01, "{rgb:?}: {found:?}");
            }
            assert_eq!(from_hsl(hsl), Rgb(rgb));
        }
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(51) {
                    let color = Rgb([r, g, b]);
                    assert_eq!(from_hsl(to_hsl(color)), color);
                }
            }
        }
    }

    #[test]
    fn a_node_has_arcs_in_and_out_and_in_the_net_those_of_its_references() {
        let mut net = Net::new("arcs");
        let p = net.add_place("P", 1);
        let (t, u) = (net.add_transition("T", 0), net.add_transition("U", 0));
        net.add_input(p, t, 1, "standard");
        net.add_output(t, p, 1);
        let r = net.add_place("", 0);
        net.places[r.0 as usize].reference = Some(p);
        net.add_input(r, u, 1, "standard");
        assert_eq!(arcs_at(&net, Node::Place(p), true), [1]);
        assert_eq!(arcs_at(&net, Node::Place(p), false), [0]);
        assert_eq!(arcs_at(&net, Node::Transition(t), true), [0]);
        assert_eq!(arcs_at(&net, Node::Transition(t), false), [1]);
        net.view = petri_core::View::Net;
        assert_eq!(arcs_at(&net, Node::Place(p), false), [0, 2]);

        assert_eq!(
            common([0, 2].into_iter().map(|i: usize| net.arcs[i].color)),
            Some(None)
        );
        net.arcs[2].color = Some(GREYS[0]);
        assert_eq!(
            common([0, 2].into_iter().map(|i: usize| net.arcs[i].color)),
            None
        );
        assert_eq!(
            common(std::iter::once(net.arcs[2].color)),
            Some(Some(GREYS[0]))
        );
    }
    #[test]
    fn links_keep_their_colour_when_they_lead_elsewhere() {
        use crate::diagram;
        let mut net = Net::new("N");
        for x in [0.0, 100.0, 200.0] {
            diagram::add_place(&mut net, egui::Pos2::new(x, 0.0));
        }
        let p = [0, 1, 2].map(diagram::place_id);
        diagram::connect_reference(&mut net, p[0], p[1]);
        net.view = View::Objects;
        assert_eq!(links_at(&net, p[0]), [p[0]]);
        assert_eq!(links_at(&net, p[1]), [p[0]]);
        assert!(links_at(&net, p[2]).is_empty());
        net.places[p[0].0 as usize].line.color = Some(GREYS[1]);
        net.places[p[0].0 as usize].line.objects.bends = vec![[50.0, 50.0]];
        diagram::connect_reference(&mut net, p[0], p[2]);
        let line = &net.places[p[0].0 as usize].line;
        assert_eq!(
            (line.color, line.objects.is_empty()),
            (Some(GREYS[1]), true)
        );
        // As a copy's link leads there.
        net.places[p[0].0 as usize].copy_references = vec![None, Some(p[1])];
        assert_eq!(links_at(&net, p[1]), [p[0]]);
        net.view = View::Net;
        assert!(links_at(&net, p[0]).is_empty());
    }
}
