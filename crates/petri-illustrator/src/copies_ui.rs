//! What the copies of an object ×N have of their own: a window with a table, a row for each copy
//! and a column for each parameter and outside place that differs between them.
//!
//! The first row is the object itself: its values and links are those its panel shows, and the
//! copies without some of their own have them too.

use eframe::egui::{self, RichText, Vec2};
use petri_core::{Net, ObjectId, ParameterTarget, ParameterValue, PlaceId};

use crate::app::App;
use crate::diagram::{self, Node, Selection};
use crate::i18n::{tr, trf};
use crate::templates;

/// Something the copies may differ in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Column {
    /// A parameter of the object's template.
    Parameter(String),
    /// A reference place: which place it stands for.
    Place(PlaceId),
}

const COLUMN_WIDTH: f32 = 136.0;
const NUMBER_WIDTH: f32 = 26.0;

/// What the copies of `o` may differ in: its parameters, then its connected places.
pub(crate) fn columns(net: &Net, o: ObjectId) -> Vec<Column> {
    let parameters = templates::template_of(net, o)
        .filter(|_| !templates::inside_instance(net, o))
        .into_iter()
        .flat_map(|t| {
            // The tokens of a place that is one for all the copies do not differ.
            let one = |p: &&petri_core::Parameter| {
                matches!(p.target, ParameterTarget::Tokens { place }
                    if p.objects.is_empty()
                        && t.net.places.iter().any(|q| q.role == Some(place) && q.shared))
            };
            t.parameters.iter().filter(move |p| !one(p))
        })
        .map(|p| Column::Parameter(p.name.clone()));
    let places = (0..net.places.len())
        .map(diagram::place_id)
        .filter(|&p| {
            let object = net.places[p.0 as usize].object;
            net.places[p.0 as usize].reference.is_some()
                && net.counted_around(object) == Some(o)
                && templates::may_unlink(net, p)
                && !(Node::Place(net.resolve(p)).object(net)).is_some_and(|t| net.within(t, o))
        })
        .map(Column::Place);
    parameters.chain(places).collect()
}

/// Whether the copies of `o` have values of their own in `column`.
pub(crate) fn differs(net: &Net, o: ObjectId, column: &Column) -> bool {
    match column {
        Column::Parameter(name) => {
            (net.objects[o.0 as usize].copies.iter()).any(|c| c.contains_key(name))
        }
        Column::Place(p) => !net.places[p.0 as usize].copy_references.is_empty(),
    }
}

pub(crate) fn title(net: &Net, o: ObjectId, column: &Column) -> String {
    match column {
        Column::Parameter(name) => name.clone(),
        Column::Place(p) => {
            let name = net.place_name(*p);
            match net.places[p.0 as usize].object.filter(|&home| home != o) {
                Some(home) => format!("{}.{name}", net.objects[home.0 as usize].name),
                None => name.to_owned(),
            }
        }
    }
}

/// Gives the copies values of their own in `column`, at first all as the object's, or takes
/// them away.
pub(crate) fn set_differs(net: &mut Net, o: ObjectId, column: &Column, own: bool) {
    let count = net.objects[o.0 as usize].count as usize;
    match column {
        Column::Parameter(name) => {
            if !own {
                let copies = &mut net.objects[o.0 as usize].copies;
                for copy in copies.iter_mut() {
                    copy.remove(name);
                }
                if copies.iter().all(std::collections::BTreeMap::is_empty) {
                    copies.clear();
                }
                for k in 1..net.objects[o.0 as usize].copy_symbols.len() {
                    bind(net, o, name, k, None);
                }
            } else if let Some(value) = value(net, o, name, 0) {
                for k in 1..count {
                    set_value(net, o, name, k, value.clone());
                }
            }
        }
        Column::Place(p) => {
            net.places[p.0 as usize].copy_references =
                if own { vec![None; count] } else { Vec::new() };
        }
    }
}

/// The value of parameter `name` in copy `k` of `o`.
fn value(net: &Net, o: ObjectId, name: &str, k: usize) -> Option<ParameterValue> {
    let object = &net.objects[o.0 as usize];
    let own = if k == 0 { None } else { object.copies.get(k) };
    if let Some(value) = (own.and_then(|c| c.get(name))).or_else(|| object.values.get(name)) {
        return Some(value.clone());
    }
    let template = templates::template_of(net, o)?;
    let parameter = template.parameters.iter().find(|p| p.name == name)?;
    templates::template_value(template, parameter)
}

pub(crate) fn set_value(
    net: &mut Net,
    o: ObjectId,
    name: &str,
    k: usize,
    mut value: ParameterValue,
) {
    let target = templates::template_of(net, o)
        .and_then(|t| t.parameters.iter().find(|p| p.name == name))
        .map(|p| p.target);
    if matches!(target, Some(ParameterTarget::Weight { .. })) && value == ParameterValue::Number(0)
    {
        value = ParameterValue::Number(1);
    }
    set_symbol(net, o, name, k, None);
    let object = &mut net.objects[o.0 as usize];
    if k == 0 {
        // The object's own row; its copies keep theirs.
        if let Some(first) = object.copies.first_mut() {
            first.remove(name);
        }
        object.values.insert(name.to_owned(), value);
        return;
    }
    if object.copies.len() <= k {
        object.copies.resize_with(k + 1, Default::default);
    }
    object.copies[k].insert(name.to_owned(), value);
}

/// The model parameter the value of copy `k` is bound to.
fn bound<'a>(net: &'a Net, o: ObjectId, name: &str, k: usize) -> Option<&'a String> {
    net.objects[o.0 as usize].copy_symbols.get(k)?.get(name)
}

/// Binds the value of copy `k` to model parameter `symbol`, whose value it takes, or frees it.
/// A model parameter whose value does not fit is passed over.
pub(crate) fn bind(net: &mut Net, o: ObjectId, name: &str, k: usize, symbol: Option<&str>) {
    if let Some(symbol) = symbol {
        let number = net.symbol(symbol).map(|s| s.value);
        let Some(new) = number.and_then(|n| value(net, o, name, k)?.with_number(n)) else {
            return;
        };
        set_value(net, o, name, k, new);
    }
    set_symbol(net, o, name, k, symbol.map(str::to_owned));
}

/// Notes which model parameter the value of copy `k` is bound to.
pub(crate) fn set_symbol(net: &mut Net, o: ObjectId, name: &str, k: usize, symbol: Option<String>) {
    let bound = &mut net.objects[o.0 as usize].copy_symbols;
    if let Some(symbol) = symbol {
        if bound.len() <= k {
            bound.resize_with(k + 1, Default::default);
        }
        bound[k].insert(name.to_owned(), symbol);
    } else if let Some(copy) = bound.get_mut(k) {
        copy.remove(name);
    }
    if bound.iter().all(std::collections::BTreeMap::is_empty) {
        bound.clear();
    }
}

/// The place reference place `p` stands for in copy `k`.
fn target(net: &Net, p: PlaceId, k: usize) -> PlaceId {
    net.resolve_in(p, |_| Some(k))
}

pub(crate) fn set_target(net: &mut Net, p: PlaceId, k: usize, to: PlaceId) {
    let place = &mut net.places[p.0 as usize];
    if k == 0 {
        if let Some(first) = place.copy_references.first_mut() {
            *first = None;
        }
        if place.reference != Some(to) {
            place.reference = Some(to);
            place.line = petri_core::LinkLine::default();
        }
        return;
    }
    if place.copy_references.len() <= k {
        place.copy_references.resize(k + 1, None);
    }
    place.copy_references[k] = Some(to);
}

/// A name without the number at its end, and that number.
fn numbered(name: &str) -> (&str, Option<u64>) {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (stem, name[stem.len()..].parse().ok())
}

/// The places numbered like `p` (Output 1, Output 2…) that lie where it does, by number.
fn family(net: &Net, p: PlaceId) -> Vec<PlaceId> {
    let first = &net.places[p.0 as usize];
    let (stem, number) = numbered(&first.name);
    if number.is_none() {
        return Vec::new();
    }
    let mut found: Vec<(u64, PlaceId)> = (net.places.iter().enumerate())
        .filter(|(_, q)| q.reference.is_none() && q.object == first.object)
        .filter_map(|(i, q)| {
            let (s, n) = numbered(&q.name);
            (s == stem).then_some((n?, diagram::place_id(i)))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, q)| q).collect()
}

/// Links the copies in turn to the places numbered like that of the first: Output 2, 3, 4, 1
/// from Output 2 on. Returns whether there are any.
pub(crate) fn link_in_turn(net: &mut Net, o: ObjectId, p: PlaceId) -> bool {
    let first = target(net, p, 0);
    let family = family(net, first);
    let Some(at) = family
        .iter()
        .position(|&q| q == first)
        .filter(|_| family.len() > 1)
    else {
        return false;
    };
    for k in 1..net.objects[o.0 as usize].count as usize {
        set_target(net, p, k, family[(at + k) % family.len()]);
    }
    true
}

/// An item of a list of values.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    Number(f64),
    /// A model parameter to bind the value to.
    Symbol(String),
}

/// The items of a list such as `2 3.5 4`, `2; 3,5; 4`, `2, 3, 4` or `t1, t2, t3`: numbers and
/// model parameters of `net`.
pub(crate) fn parse_list(net: &Net, text: &str) -> Option<Vec<Item>> {
    let text = text.trim();
    let spaced = text.contains(|c: char| c == ';' || c.is_whitespace());
    text.split(|c: char| c == ';' || c.is_whitespace() || (!spaced && c == ','))
        .map(|item| item.trim_matches(','))
        .filter(|item| !item.is_empty())
        .map(|item| {
            if net.symbol(item).is_some() {
                return Some(Item::Symbol(item.to_owned()));
            }
            let number = item.replace(',', ".").parse::<f64>().ok()?;
            number.is_finite().then_some(Item::Number(number))
        })
        .collect()
}

/// Gives the copies the values of a list, one each from the first on; items past the last copy,
/// and copies past the last item, are left.
pub(crate) fn fill(net: &mut Net, o: ObjectId, name: &str, items: &[Item]) {
    let count = net.objects[o.0 as usize].count as usize;
    for (k, item) in items.iter().enumerate().take(count) {
        match item {
            Item::Number(n) => {
                if let Some(new) = value(net, o, name, k).and_then(|v| v.with_number(*n)) {
                    set_value(net, o, name, k, new);
                }
            }
            Item::Symbol(symbol) => bind(net, o, name, k, Some(symbol)),
        }
    }
}

/// What a cell of a value was changed to.
enum Change {
    Value(ParameterValue),
    /// Bound to this model parameter, or freed.
    Bound(Option<String>),
}

/// The field for one value, bound to a model parameter if `bound`; `symbols` are those there are.
fn cell(
    ui: &mut egui::Ui,
    mut value: ParameterValue,
    bound: Option<&String>,
    symbols: &[String],
) -> Option<Change> {
    let before = value.clone();
    let more = if let Some(name) = bound {
        ui.button(name)
            .on_hover_text(tr("The value of this model parameter"))
    } else {
        match &mut value {
            ParameterValue::Delay(delay) => {
                let mut mean = delay.mean();
                if delay.with_mean(mean).is_some() {
                    let field = egui::DragValue::new(&mut mean)
                        .speed(0.1)
                        .range(0.0..=f64::MAX)
                        .max_decimals(4);
                    if crate::tools_ui::number(ui, field).changed()
                        && let Some(new) = delay.with_mean(mean)
                    {
                        *delay = new;
                    }
                }
            }
            ParameterValue::Number(n) => {
                crate::tools_ui::number(ui, egui::DragValue::new(n).speed(0.1));
            }
            ParameterValue::Tokens(n) => {
                let field = egui::DragValue::new(n)
                    .speed(0.1)
                    .custom_parser(crate::numbers::parse_count);
                crate::tools_ui::number(ui, field);
            }
            ParameterValue::Channels(c) => crate::simulate::channels_editor(ui, c),
        }
        let delay = match &value {
            ParameterValue::Delay(d) => Some(crate::canvas::delay_text(d)),
            _ if symbols.is_empty() => {
                return (value != before).then_some(Change::Value(value));
            }
            _ => None,
        };
        let more = ui.button("…");
        match delay {
            Some(text) => more.on_hover_text(text),
            None => more,
        }
    };
    let mut change = None;
    egui::Popup::menu(&more)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(180.0);
            if bound.is_none()
                && let ParameterValue::Delay(delay) = &mut value
            {
                crate::simulate::delay_editor(ui, delay);
            }
            if !symbols.is_empty() {
                ui.label(RichText::new(tr("Model parameter")).strong());
                if ui.selectable_label(bound.is_none(), tr("none")).clicked() {
                    change = Some(Change::Bound(None));
                }
                for name in symbols {
                    if ui.selectable_label(bound == Some(name), name).clicked() {
                        change = Some(Change::Bound(Some(name.clone())));
                    }
                }
            }
        });
    change.or_else(|| (value != before).then_some(Change::Value(value)))
}

/// Room of a column, so that the rows line up.
fn slot(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let size = Vec2::new(width, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(size);
            ui.set_max_width(width);
            add(ui);
        },
    );
}

impl App {
    /// The button of the copies' table in the panel of `o`, and what differs between them.
    pub(crate) fn copies_section(&mut self, ui: &mut egui::Ui, o: ObjectId) {
        let own: Vec<String> = columns(&self.net, o)
            .iter()
            .filter(|c| differs(&self.net, o, c))
            .map(|c| title(&self.net, o, c))
            .collect();
        if ui
            .button(tr("Differences between copies…"))
            .on_hover_text(tr(
                "A table of the copies: values of parameters and outside places that each has \
                 of its own",
            ))
            .clicked()
        {
            self.copies_open = !self.copies_open;
        }
        let note = if own.is_empty() {
            tr("The copies are alike. A place shared with other objects is one for all of them.")
                .to_owned()
        } else {
            trf!(
                "Each copy has its own: {list}. The panel and the canvas show the first copy.",
                list = own.join(", ")
            )
        };
        ui.label(RichText::new(note).weak().small());
    }

    /// The table of the copies of the selected object.
    pub(crate) fn copies_window(&mut self, ctx: &egui::Context) {
        let object = match self.selection.as_slice() {
            &[Selection::Object(o)] if self.mode == crate::app::Mode::Edit => o,
            _ => return,
        };
        if !self.copies_open || self.net.objects[object.0 as usize].count < 2 {
            return;
        }
        let mut open = true;
        let screen = ctx.content_rect();
        // Room for all the columns, if the screen has it.
        let shown = columns(&self.net, object);
        let shown = shown.iter().filter(|c| differs(&self.net, object, c));
        #[allow(clippy::cast_precision_loss)]
        let width = (NUMBER_WIDTH + (COLUMN_WIDTH + 24.0) * shown.count() as f32)
            .clamp(300.0, (screen.width() - 80.0).max(300.0));
        egui::Window::new(trf!(
            "Copies of {name}",
            name = self.net.object_label(object)
        ))
        .id(egui::Id::unique("copies-of-object"))
        .open(&mut open)
        .collapsible(false)
        .min_width(width)
        // At the bottom of the canvas, off the object itself.
        .pivot(egui::Align2::LEFT_BOTTOM)
        .default_pos(screen.left_bottom() + Vec2::new(310.0, -50.0))
        .show(ctx, |ui| self.copies_table(ui, object));
        self.copies_open = open;
    }

    fn copies_table(&mut self, ui: &mut egui::Ui, o: ObjectId) {
        let columns = columns(&self.net, o);
        if columns.is_empty() {
            ui.label(tr(
                "Nothing can differ yet: copies differ in the parameters of a template (make one \
                 of this object) and in the places of other objects it is connected to.",
            ));
            return;
        }
        let net = &mut self.net;
        ui.label(tr("What differs between the copies:"));
        ui.horizontal_wrapped(|ui| {
            for column in &columns {
                let own = differs(net, o, column);
                if ui.selectable_label(own, title(net, o, column)).clicked() {
                    set_differs(net, o, column, !own);
                }
            }
        });
        let columns: Vec<Column> = (columns.into_iter())
            .filter(|c| differs(net, o, c))
            .collect();
        if columns.is_empty() {
            return;
        }
        ui.separator();
        let targets: Vec<(PlaceId, String)> = (0..net.places.len())
            .map(diagram::place_id)
            .filter(|&q| net.places[q.0 as usize].reference.is_none())
            .filter(|&q| !(Node::Place(q).object(net)).is_some_and(|t| net.within(t, o)))
            .map(|q| (q, net.qualified_place_name(q)))
            .collect();
        let symbols: Vec<String> = net.symbols.iter().map(|s| s.name.clone()).collect();
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.vertical(|ui| {
                copies_header(ui, net, o, &columns);
                let count = net.objects[o.0 as usize].count as usize;
                let height = ui.spacing().interact_size.y;
                egui::ScrollArea::vertical()
                    .id_salt("copies-rows")
                    .max_height(360.0)
                    .show_rows(ui, height, count, |ui, rows| {
                        for k in rows {
                            ui.push_id(k, |ui| {
                                copies_row(ui, net, o, &columns, k, &targets, &symbols)
                            });
                        }
                    });
            });
        });
    }
}

/// The names of the columns, and what fills a whole one.
fn copies_header(ui: &mut egui::Ui, net: &mut Net, o: ObjectId, columns: &[Column]) {
    ui.horizontal(|ui| {
        slot(ui, NUMBER_WIDTH, |_| {});
        for column in columns {
            slot(ui, COLUMN_WIDTH, |ui| {
                let name = RichText::new(title(net, o, column)).strong();
                ui.add(egui::Label::new(name).truncate());
            });
        }
    });
    ui.horizontal(|ui| {
        slot(ui, NUMBER_WIDTH, |_| {});
        for column in columns {
            slot(ui, COLUMN_WIDTH, |ui| match column {
                Column::Parameter(name) => {
                    let id = ui.scope_id().with(("copies-list", o, name));
                    let mut text: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
                    let list = crate::tools_ui::field(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut text)
                                .hint_text(tr("list: 2; 3.5; 4"))
                                .desired_width(COLUMN_WIDTH - 12.0),
                        )
                    })
                    .on_hover_text(tr(
                        "Values of all the copies at once, one after another: numbers (of a delay, its \
                         mean) or names of model parameters",
                    ));
                    if list.changed()
                        && let Some(items) = parse_list(net, &text)
                    {
                        fill(net, o, name, &items);
                    }
                    if list.lost_focus() {
                        text.clear();
                    }
                    ui.data_mut(|d| d.insert_temp(id, text));
                }
                Column::Place(p) => {
                    let several = family(net, target(net, *p, 0)).len() > 1;
                    if ui
                        .add_enabled(several, egui::Button::new(tr("In turn")))
                        .on_hover_text(tr(
                            "From the first copy's place on, the places numbered like it, going \
                             round: Output 2, Output 3, Output 1",
                        ))
                        .clicked()
                    {
                        link_in_turn(net, o, *p);
                    }
                }
            });
        }
    });
}

fn copies_row(
    ui: &mut egui::Ui,
    net: &mut Net,
    o: ObjectId,
    columns: &[Column],
    k: usize,
    targets: &[(PlaceId, String)],
    symbols: &[String],
) {
    ui.horizontal(|ui| {
        slot(ui, NUMBER_WIDTH, |ui| {
            ui.weak((k + 1).to_string());
        });
        for (i, column) in columns.iter().enumerate() {
            slot(ui, COLUMN_WIDTH, |ui| match column {
                Column::Parameter(name) => {
                    let Some(now) = value(net, o, name, k) else {
                        return;
                    };
                    match cell(ui, now, bound(net, o, name, k), symbols) {
                        Some(Change::Value(value)) => set_value(net, o, name, k, value),
                        Some(Change::Bound(symbol)) => bind(net, o, name, k, symbol.as_deref()),
                        None => {}
                    }
                }
                Column::Place(p) => {
                    let now = target(net, *p, k);
                    let mut chosen = now;
                    crate::tools_ui::field(ui, |ui| {
                        crate::tools_ui::dropdown(("copy-place", i))
                            .width(COLUMN_WIDTH - 12.0)
                            .truncate()
                            .selected_text(net.qualified_place_name(now))
                            .show_ui(ui, |ui| {
                                for (q, name) in targets {
                                    ui.selectable_value(&mut chosen, *q, name);
                                }
                            });
                    });
                    if chosen != now {
                        set_target(net, *p, k, chosen);
                    }
                }
            });
        }
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use petri_core::{Delay, Parameter};

    /// Outputs 1 to 4 and a port ×4 that sends to one of them after `t`.
    pub(crate) fn ports() -> (Net, ObjectId, PlaceId) {
        let mut net = Net::new("n");
        for n in 1..=4 {
            net.add_place(format!("Output {n}"), 0);
        }
        let port = net.add_object("Port", 0);
        let ready = net.add_place("Ready", 1);
        let out = net.add_place("Out", 0);
        let send = net.add_transition("Send", 0);
        for p in [ready, out] {
            net.places[p.0 as usize].object = Some(port);
        }
        net.transitions[send.0 as usize].object = Some(port);
        net.add_input(ready, send, 1, "standard");
        net.add_output(send, ready, 1);
        net.add_output(send, out, 1);
        net.places[out.0 as usize].reference = Some(PlaceId(1));
        let (index, _) = templates::from_object(&mut net, port).unwrap();
        let template = &mut net.templates[index];
        let role = template.net.transitions[0].role.unwrap();
        template.parameters.push(Parameter {
            name: "t".to_owned(),
            target: ParameterTarget::Delay { transition: role },
            objects: Vec::new(),
        });
        templates::derive_all(&mut net);
        net.objects[port.0 as usize].count = 4;
        let out = (net.places.iter())
            .position(|p| p.object == Some(port) && p.reference.is_some())
            .map(diagram::place_id)
            .unwrap();
        (net, port, out)
    }

    #[test]
    fn lists_are_read_with_points_and_commas() {
        let mut net = Net::new("n");
        let list = |net: &Net, s| parse_list(net, s).unwrap_or_default();
        let n = |all: &[f64]| all.iter().map(|&n| Item::Number(n)).collect::<Vec<_>>();
        assert_eq!(list(&net, "2,3,4"), n(&[2.0, 3.0, 4.0]));
        assert_eq!(list(&net, " 2; 3,5;4.25 "), n(&[2.0, 3.5, 4.25]));
        assert_eq!(list(&net, "2, 3, 4,"), n(&[2.0, 3.0, 4.0]));
        assert_eq!(parse_list(&net, "2 t1"), None);
        net.symbols.push(petri_core::Symbol {
            name: "t1".to_owned(),
            value: 7.0,
        });
        let mixed = [Item::Number(2.0), Item::Symbol("t1".to_owned())];
        assert_eq!(list(&net, "2, t1"), mixed);
    }

    #[test]
    fn the_table_gives_copies_values_and_places() {
        let (mut net, port, out) = ports();
        let t = Column::Parameter("t".to_owned());
        assert_eq!(columns(&net, port), [t.clone(), Column::Place(out)]);
        assert!(!net.copies_differ(port));

        set_differs(&mut net, port, &t, true);
        fill(
            &mut net,
            port,
            "t",
            &[2.0, 3.5, 4.0, 5.0, 6.0].map(Item::Number),
        );
        set_differs(&mut net, port, &Column::Place(out), true);
        assert!(link_in_turn(&mut net, port, out));
        let names: Vec<_> = (0..4)
            .map(|k| net.place_name(target(&net, out, k)).to_owned())
            .collect();
        assert_eq!(names, ["Output 2", "Output 3", "Output 4", "Output 1"]);
        let mean = |net: &Net, k| match value(net, port, "t", k) {
            Some(ParameterValue::Delay(d)) => d.mean(),
            _ => f64::NAN,
        };
        assert_eq!([0, 1, 2, 3].map(|k| mean(&net, k)), [2.0, 3.5, 4.0, 5.0]);

        // The template keeps the instance as it is, and the run has four different ports.
        templates::derive_all(&mut net);
        let registry = petri_core::ArcKindRegistry::with_builtins();
        net.validate(&registry).unwrap();
        let mut run = petri_sim::Simulation::new(&net, &registry, 1).unwrap();
        run.run_until(20.5, &registry).unwrap();
        let marking = run.marking();
        let tokens: Vec<u64> = (0..4).map(|p| marking.get(PlaceId(p)).unwrap()).collect();
        assert_eq!(tokens, [4, 10, 5, 5]);

        // The first row is the object itself.
        assert_eq!(
            net.objects[port.0 as usize].values["t"],
            ParameterValue::Delay(Delay::Constant { value: 2.0 })
        );
        set_differs(&mut net, port, &t, false);
        set_differs(&mut net, port, &Column::Place(out), false);
        assert!(net.objects[port.0 as usize].copies.is_empty());
        assert!(!net.copies_differ(port));
    }

    /// T = {t1, t2, t3, t4}: the copies follow the model parameters.
    #[test]
    fn values_of_copies_may_be_model_parameters() {
        let (mut net, port, _) = ports();
        for n in 1..=4 {
            net.symbols.push(petri_core::Symbol {
                name: format!("t{n}"),
                value: f64::from(n),
            });
        }
        let items = parse_list(&net, "t1, t2, t3, t4").unwrap();
        fill(&mut net, port, "t", &items);
        net.symbols[0].value = 10.0;
        net.symbols[2].value = 30.0;
        assert!(net.rename_symbol("t2", "second"));
        templates::derive_all(&mut net);
        let mean = |net: &Net, k| match value(net, port, "t", k) {
            Some(ParameterValue::Delay(d)) => d.mean(),
            _ => f64::NAN,
        };
        assert_eq!([0, 1, 2, 3].map(|k| mean(&net, k)), [10.0, 2.0, 30.0, 4.0]);
        assert_eq!(net.transitions[0].delay, Delay::Constant { value: 10.0 });
        assert_eq!(bound(&net, port, "t", 1).unwrap(), "second");
        assert_eq!(net.uses_of_symbol("second").count(), 1);
        // A number typed over one frees it; a removed one leaves its value.
        set_value(
            &mut net,
            port,
            "t",
            1,
            ParameterValue::Delay(Delay::Constant { value: 5.0 }),
        );
        assert_eq!(bound(&net, port, "t", 1), None);
        net.remove_symbol("t3");
        templates::derive_all(&mut net);
        assert_eq!([0, 1, 2, 3].map(|k| mean(&net, k)), [10.0, 5.0, 30.0, 4.0]);
        let registry = petri_core::ArcKindRegistry::with_builtins();
        net.validate(&registry).unwrap();
        net.symbols[0].value = -1.0;
        assert!(net.validate(&registry).is_err());
    }

    #[test]
    fn the_places_of_copies_follow_edits() {
        let (mut net, port, out) = ports();
        set_differs(&mut net, port, &Column::Place(out), true);
        link_in_turn(&mut net, port, out);
        // The whole model copied beside itself: its copy goes to the places of the copy.
        let all: Vec<Selection> = diagram::nodes(&net).map(Selection::Node).collect();
        let before = net.places.len();
        let fragment = diagram::extract(&net, &all);
        diagram::merge(&mut net, &fragment, Vec2::splat(500.0));
        let copy = diagram::place_id(before + out.0 as usize);
        let at = |net: &Net, p, k| target(net, p, k).0 as usize;
        assert_eq!(at(&net, copy, 1), before + at(&net, out, 1));
        // The port alone copied: it goes where the first does.
        let twin = diagram::duplicate_object(&mut net, port, Vec2::splat(900.0)).unwrap();
        let same = (net.places.iter())
            .position(|p| p.object == Some(twin) && p.reference.is_some())
            .map(diagram::place_id)
            .unwrap();
        assert_eq!(target(&net, same, 1), target(&net, out, 1));
        // Lines to the three other places too, and an arc to each in the plain net.
        assert_eq!(net.other_references(out).len(), 3);
        let (net, _, out) = {
            let (mut net, port, out) = ports();
            set_differs(&mut net, port, &Column::Place(out), true);
            link_in_turn(&mut net, port, out);
            (net, port, out)
        };
        let drawing = crate::links::drawing(&net, &diagram::frames(&net));
        assert_eq!(
            drawing.lines.iter().filter(|l| l.reference == out).count(),
            4
        );
        let plain = crate::export::fused(&net);
        for p in 0..4 {
            assert!(plain.arcs.iter().any(|a| a.place == PlaceId(p)));
        }
    }
}
