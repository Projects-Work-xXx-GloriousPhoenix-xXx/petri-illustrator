//! The Rust function that builds a Petri object with `petri-core`, and the window that shows it.
//!
//! The function of an object adds it to a net and takes the places it shares with others as
//! arguments; the function of the whole net returns the net. Drawing (positions, lines, folding)
//! is left out: it does not change what the net does.

use std::collections::HashMap;
use std::fmt::Write as _;

use eframe::egui;
use petri_core::{
    Arc, Delay, Direction, Net, ObjectId, Parameter, ParameterTarget, PlaceId, TransitionId,
};

use crate::app::App;
use crate::diagram::{Node, Selection, place_id, transition_id};
use crate::i18n::{tr, trf};

fn object_id(i: usize) -> ObjectId {
    ObjectId(u32::try_from(i).unwrap_or(u32::MAX))
}

/// Words that cannot name a variable: Rust's own and those the function uses.
const TAKEN: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "net", "override", "p", "priv",
    "pub", "ref", "return", "self", "static", "struct", "super", "t", "trait", "true", "try",
    "type", "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield", "_",
];

/// The words of `text`: runs of letters and digits, in small letters, parted at capitals too.
fn words(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut small = false;
    for c in text.chars() {
        let letter = c.is_alphabetic() || c.is_ascii_digit();
        if !letter || (small && c.is_uppercase()) {
            words.push(String::new());
        }
        if letter && let Some(word) = words.last_mut() {
            word.extend(c.to_lowercase());
        }
        small = c.is_lowercase() || c.is_ascii_digit();
    }
    words.retain(|w| !w.is_empty());
    words
}

/// `text` as the name of a variable, or `other` if nothing of it can be in one.
fn snake(text: &str, other: &str) -> String {
    let name = words(text).join("_");
    match name.chars().next() {
        None => other.to_owned(),
        Some(c) if c.is_ascii_digit() => format!("{other}_{name}"),
        Some(_) => name,
    }
}

/// `text` as the name of a type.
fn camel(text: &str) -> String {
    let name: String = (words(text).iter())
        .flat_map(|w| {
            let mut letters = w.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect::<Vec<char>>()
        })
        .collect();
    let imported = [
        "Delay",
        "Net",
        "ObjectId",
        "PlaceId",
        "TransitionId",
        "Some",
        "Self",
    ];
    if name.is_empty() || name.starts_with(char::is_numeric) || imported.contains(&name.as_str()) {
        format!("Object{name}")
    } else {
        name
    }
}

/// Names given so far, all different.
#[derive(Default)]
struct Names(Vec<String>);

impl Names {
    fn give(&mut self, name: String) -> String {
        let mut free = name.clone();
        let mut n = 2;
        while TAKEN.contains(&free.as_str()) || self.0.contains(&free) {
            free = format!("{name}_{n}");
            n += 1;
        }
        self.0.push(free.clone());
        free
    }
}

/// An argument of the function: a symbol of the net or a parameter of the object's template.
struct Argument {
    source: String,
    name: String,
    /// The type of the fields it sets; `f64` if they are of different types.
    kind: &'static str,
}

struct Writer<'a> {
    net: &'a Net,
    root: Option<ObjectId>,
    names: Names,
    arguments: Vec<Argument>,
}

impl Writer<'_> {
    /// Whether nodes of `object` are part of the function.
    fn inside(&self, object: Option<ObjectId>) -> bool {
        match (self.root, object) {
            (None, _) => true,
            (Some(root), Some(o)) => o == root || self.net.within(o, root),
            (Some(_), None) => false,
        }
    }

    /// The expression for a field of type `kind`: an argument if it is bound to one, else
    /// `value`.
    fn field(
        &mut self,
        parameter: Option<String>,
        symbol: Option<&String>,
        kind: &'static str,
        value: String,
    ) -> String {
        let Some(source) = parameter.or_else(|| symbol.cloned()) else {
            return value;
        };
        let i = match self.arguments.iter().position(|a| a.source == source) {
            Some(i) => i,
            None => {
                let name = self.names.give(snake(&source, "value"));
                self.arguments.push(Argument { source, name, kind });
                self.arguments.len() - 1
            }
        };
        let argument = &mut self.arguments[i];
        if argument.kind == kind {
            argument.name.clone()
        } else {
            argument.kind = "f64";
            if kind == "f64" {
                argument.name.clone()
            } else {
                format!("{} as {kind}", argument.name)
            }
        }
    }

    /// The parameter of the root's template that sets this field of a node of `object`.
    fn parameter(
        &self,
        object: Option<ObjectId>,
        is: impl Fn(&ParameterTarget) -> bool,
    ) -> Option<String> {
        let (root, object) = (self.root?, object?);
        let template = crate::templates::template_of(self.net, root)?;
        let role = self.net.objects.get(object.0 as usize)?.role;
        let reaches = |p: &Parameter| {
            if object == root {
                p.objects.is_empty()
            } else {
                role.is_some_and(|r| p.objects.contains(&r))
            }
        };
        (template.parameters.iter())
            .find(|p| reaches(p) && is(&p.target))
            .map(|p| p.name.clone())
    }

    fn weight(&mut self, arc: &Arc) -> String {
        let place = self.net.places[arc.place.0 as usize].role;
        let transition = &self.net.transitions[arc.transition.0 as usize];
        let parameter = self.parameter(transition.object, |target| {
            matches!(target, ParameterTarget::Weight { place: p, transition: t, direction }
                if Some(*p) == place && Some(*t) == transition.role && *direction == arc.direction)
        });
        let symbol = arc.weight_symbol.as_ref();
        self.field(parameter, symbol, "i64", arc.weight.to_string())
    }

    fn delay(&mut self, i: usize) -> String {
        let t = &self.net.transitions[i];
        let parameter = self.parameter(
            t.object,
            |x| matches!(x, ParameterTarget::Delay { transition } if Some(*transition) == t.role),
        );
        let symbol = t.symbols.delay.as_ref();
        let mut mean =
            |mean: f64| self.field(parameter.clone(), symbol, "f64", format!("{mean:?}"));
        match &t.delay {
            Delay::Constant { value } => match mean(*value).as_str() {
                "value" => "Delay::Constant { value }".to_owned(),
                value => format!("Delay::Constant {{ value: {value} }}"),
            },
            Delay::Uniform { mean: m, spread } => {
                format!("Delay::Uniform {{ {}, spread: {spread:?} }}", of(&mean(*m)))
            }
            Delay::Exponential { mean: m } => {
                format!("Delay::Exponential {{ {} }}", of(&mean(*m)))
            }
            Delay::Normal { mean: m, deviation } => format!(
                "Delay::Normal {{ {}, deviation: {deviation:?} }}",
                of(&mean(*m))
            ),
            Delay::Erlang { mean: m, shape } => {
                format!("Delay::Erlang {{ {}, shape: {shape} }}", of(&mean(*m)))
            }
            Delay::Empirical { points } => {
                format!("Delay::Empirical {{ points: vec!{points:?} }}")
            }
        }
    }

    /// The lines that set the fields of transition `i`, called `name`, that are not the usual.
    fn transition(&mut self, i: usize, name: &str, out: &mut String) {
        let t = &self.net.transitions[i];
        if t.delay != Delay::default()
            || t.symbols.delay.is_some()
            || self
                .parameter(
                    t.object,
                    |x| matches!(x, ParameterTarget::Delay { transition } if Some(*transition) == t.role),
                )
                .is_some()
        {
            let delay = self.delay(i);
            let _ = writeln!(out, "    net[{name}].delay = {delay};");
        }
        if let Some(channels) = t.channels {
            let parameter = self.parameter(
                t.object,
                |x| matches!(x, ParameterTarget::Channels { transition } if Some(*transition) == t.role),
            );
            let symbol = t.symbols.channels.as_ref();
            let channels = self.field(parameter, symbol, "u32", channels.to_string());
            let _ = writeln!(out, "    net[{name}].channels = Some({channels});");
        }
        #[allow(clippy::float_cmp)]
        if t.probability != 1.0 || t.symbols.probability.is_some() {
            let symbol = t.symbols.probability.as_ref();
            let probability = self.field(None, symbol, "f64", format!("{:?}", t.probability));
            let _ = writeln!(out, "    net[{name}].probability = {probability};");
        }
    }
}

/// The field `mean` with the value `mean`.
fn of(mean: &str) -> String {
    if mean == "mean" {
        mean.to_owned()
    } else {
        format!("mean: {mean}")
    }
}

/// `items` in `open` and `close`: in one line of `room` letters if they fit, else a line each.
fn listed(open: &str, items: &[String], close: &str, indent: &str, room: usize) -> String {
    let line = format!("{open}{}{close}", items.join(", "));
    if line.chars().count() <= room {
        return line;
    }
    let mut out = format!("{open}\n");
    for item in items {
        let _ = writeln!(out, "{indent}    {item},");
    }
    out + indent + close
}

/// A line that gives `nodes` the object `object`.
fn belong(nodes: &[&str], object: &str) -> String {
    match nodes {
        [] => String::new(),
        [one] => format!("    net[{one}].object = Some({object});\n"),
        _ => {
            let nodes: Vec<String> = nodes.iter().map(|&n| n.to_owned()).collect();
            let list = listed("[", &nodes, "]", "    ", 80);
            format!("    for p in {list} {{\n        net[p].object = Some({object});\n    }}\n")
        }
    }
}

/// The function that builds `object`, or, for `None`, the whole net.
pub(crate) fn function(net: &Net, object: Option<ObjectId>) -> String {
    let mut w = Writer {
        net,
        root: object,
        names: Names::default(),
        arguments: Vec::new(),
    };
    let objects: Vec<ObjectId> = (0..net.objects.len())
        .map(object_id)
        .filter(|&o| w.inside(Some(o)))
        .collect();
    let places: Vec<PlaceId> = (0..net.places.len())
        .filter(|&i| w.inside(net.places[i].object))
        .map(place_id)
        .collect();
    let transitions: Vec<TransitionId> = (0..net.transitions.len())
        .filter(|&i| w.inside(net.transitions[i].object))
        .map(transition_id)
        .collect();
    let arcs: Vec<&Arc> = (net.arcs.iter())
        .filter(|a| transitions.contains(&a.transition))
        .collect();

    // The places outside that it works with: the arguments that come first.
    let mut place_names: HashMap<PlaceId, String> = HashMap::new();
    let mut outside = Vec::new();
    let references = places.iter().flat_map(|p| {
        let place = &net.places[p.0 as usize];
        (place.reference.into_iter()).chain(place.copy_references.iter().copied().flatten())
    });
    for p in references.chain(arcs.iter().map(|a| a.place)) {
        if !places.contains(&p) && !place_names.contains_key(&p) {
            let name = w.names.give(snake(net.place_name(p), "place"));
            outside.push(name.clone());
            place_names.insert(p, name);
        }
    }
    let object_names: HashMap<ObjectId, String> = (objects.iter())
        .map(|&o| {
            let name = if Some(o) == object {
                "object".to_owned()
            } else {
                snake(&net.objects[o.0 as usize].name, "object")
            };
            (o, w.names.give(name))
        })
        .collect();
    for &p in &places {
        let mut name = snake(net.place_name(p), "place");
        if net.places[p.0 as usize].reference.is_some() {
            name += "_ref";
        }
        place_names.insert(p, w.names.give(name));
    }
    let transition_names: HashMap<TransitionId, String> = (transitions.iter())
        .map(|&t| {
            let name = snake(&net.transitions[t.0 as usize].name, "transition");
            (t, w.names.give(name))
        })
        .collect();

    // Twice: only after the first time the types of the arguments are known.
    let mut body = String::new();
    for _ in 0..2 {
        body.clear();
        for &o in &objects {
            let made = &net.objects[o.0 as usize];
            let name = &object_names[&o];
            let _ = writeln!(
                body,
                "    let {name} = net.add_object({:?}, {});",
                made.name, made.priority
            );
            if made.count != 1 {
                let _ = writeln!(body, "    net[{name}].count = {};", made.count);
            }
            let mut own: Vec<&str> = (net.copy_values(o).iter())
                .map(|(parameter, _)| parameter.name.as_str())
                .collect();
            own.dedup();
            if !own.is_empty() {
                // They need the template, which the code does not make.
                let _ = writeln!(
                    body,
                    "    // Not here: its copies have values of their own for {}.",
                    own.join(", ")
                );
            }
        }
        for o in &objects {
            let parent = net.objects[o.0 as usize].parent;
            if let Some(parent) = parent.and_then(|p| object_names.get(&p)) {
                let _ = writeln!(
                    body,
                    "    net[{}].parent = Some({parent});",
                    object_names[o]
                );
            }
        }
        if !objects.is_empty() {
            body.push('\n');
        }
        for p in &places {
            let place = &net.places[p.0 as usize];
            let parameter = w.parameter(
                place.object,
                |x| matches!(x, ParameterTarget::Tokens { place: p } if Some(*p) == place.role),
            );
            let symbol = place.tokens_symbol.as_ref();
            let tokens = w.field(parameter, symbol, "u64", place.initial_tokens.to_string());
            let _ = writeln!(
                body,
                "    let {} = net.add_place({:?}, {tokens});",
                place_names[p], place.name
            );
        }
        for &o in &objects {
            let nodes: Vec<&str> = (places.iter())
                .filter(|p| net.places[p.0 as usize].object == Some(o))
                .map(|p| place_names[p].as_str())
                .collect();
            body += &belong(&nodes, &object_names[&o]);
        }
        for p in &places {
            if net.places[p.0 as usize].shared {
                let _ = writeln!(body, "    net[{}].shared = true;", place_names[p]);
            }
            if let Some(to) = net.places[p.0 as usize].reference {
                let _ = writeln!(
                    body,
                    "    net[{}].reference = Some({});",
                    place_names[p], place_names[&to]
                );
                let own = &net.places[p.0 as usize].copy_references;
                if !own.is_empty() {
                    let own: Vec<String> = (own.iter())
                        .map(|to| match to {
                            Some(to) => format!("Some({})", place_names[to]),
                            None => "None".to_owned(),
                        })
                        .collect();
                    let _ = writeln!(
                        body,
                        "    net[{}].copy_references = vec![{}];",
                        place_names[p],
                        own.join(", ")
                    );
                }
            }
        }
        for t in &transitions {
            let i = t.0 as usize;
            let tr = &net.transitions[i];
            let name = &transition_names[t];
            let parameter = w.parameter(
                tr.object,
                |x| matches!(x, ParameterTarget::Priority { transition } if Some(*transition) == tr.role),
            );
            let symbol = tr.symbols.priority.as_ref();
            let priority = w.field(parameter, symbol, "i64", tr.priority.to_string());
            let _ = writeln!(
                body,
                "\n    let {name} = net.add_transition({:?}, {priority});",
                tr.name
            );
            if let Some(o) = tr.object {
                body += &belong(&[name], &object_names[&o]);
            }
            w.transition(i, name, &mut body);
            // Its arcs, in the order of the net.
            for arc in arcs.iter().filter(|a| a.transition == *t) {
                let place = &place_names[&arc.place];
                let weight = w.weight(arc);
                let _ = match arc.direction {
                    Direction::Input => writeln!(
                        body,
                        "    net.add_input({place}, {name}, {weight}, {:?});",
                        arc.kind
                    ),
                    Direction::Output => {
                        writeln!(body, "    net.add_output({name}, {place}, {weight});")
                    }
                };
            }
        }
    }

    let mut arguments: Vec<String> = outside.iter().map(|p| format!("{p}: PlaceId")).collect();
    arguments.extend(
        w.arguments
            .iter()
            .map(|a| format!("{}: {}", a.name, a.kind)),
    );
    let mut used = Vec::new();
    if body.contains(" Delay::") {
        used.push("Delay");
    }
    used.push("Net");
    let Some(root) = object else {
        let name = format!("create_{}", snake(&net.name, "net"));
        let head = listed(
            &format!("pub fn {name}("),
            &arguments,
            ") -> Net {",
            "",
            100,
        );
        return format!(
            "{}\n/// The net {:?}.\n{head}\n    let mut net = Net::new({:?});\n{body}\n    net\n}}\n",
            uses(&used),
            net.name,
            net.name
        );
    };
    arguments.insert(0, "net: &mut Net".to_owned());
    used.push("ObjectId");
    if !places.is_empty() || !outside.is_empty() {
        used.push("PlaceId");
    }
    if !transitions.is_empty() {
        used.push("TransitionId");
    }
    let title = &net.objects[root.0 as usize].name;
    let made = camel(title);
    let mut fields = String::new();
    let mut names = Vec::new();
    for (name, kind) in (objects.iter().map(|o| (&object_names[o], "ObjectId")))
        .chain(places.iter().map(|p| (&place_names[p], "PlaceId")))
        .chain((transitions.iter()).map(|t| (&transition_names[t], "TransitionId")))
    {
        let _ = writeln!(fields, "    pub {name}: {kind},");
        names.push(name.clone());
    }
    let head = listed(
        &format!("pub fn create_{}(", snake(title, "object")),
        &arguments,
        &format!(") -> {made} {{"),
        "",
        100,
    );
    let result = listed(&format!("{made} {{ "), &names, " }", "    ", 60).replace("{ \n", "{\n");
    let result = if result.contains('\n') {
        result.replace("\n     }", "\n    }")
    } else {
        result
    };
    format!(
        "{}\n/// The Petri object {title:?} in a net.\n#[derive(Debug, Clone, Copy)]\n\
         pub struct {made} {{\n{fields}}}\n\n\
         /// Adds the Petri object {title:?} to `net`.\n{head}\n{body}\n    {result}\n}}\n",
        uses(&used)
    )
}

/// The line that brings in the types of the library.
fn uses(names: &[&str]) -> String {
    match names {
        [one] => format!("use petri_core::{one};\n"),
        _ => format!("use petri_core::{{{}}};\n", names.join(", ")),
    }
}

/// What the window shows the code of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shown {
    object: Option<ObjectId>,
}

impl App {
    /// Opens the window with the code of the object selected, or of the object of the nodes
    /// selected, or of the whole net.
    pub(crate) fn open_code(&mut self) {
        let net = &self.net;
        let mut objects = self.selection.iter().map(|s| match s {
            Selection::Object(o) => Some(*o),
            Selection::Node(Node::Place(p)) => net.places.get(p.0 as usize).and_then(|p| p.object),
            Selection::Node(Node::Transition(t)) => {
                net.transitions.get(t.0 as usize).and_then(|t| t.object)
            }
            Selection::Arc(_) | Selection::Link(_) => None,
        });
        let first = objects.next().flatten();
        let object = first.filter(|_| objects.all(|o| o == first));
        self.code = Some(Shown { object });
    }

    /// The window with the function of an object. It follows the net as it is changed.
    pub(crate) fn code_window(&mut self, ctx: &egui::Context) {
        let Some(mut shown) = self.code else {
            return;
        };
        let net = &self.net;
        let exists = |o: &ObjectId| (o.0 as usize) < net.objects.len();
        shown.object = shown.object.filter(exists);
        let code = function(net, shown.object);
        let whole = tr("The whole net");
        let mut open = true;
        let mut copied = false;
        egui::Window::new(tr("Code"))
            .open(&mut open)
            .collapsible(false)
            .default_size([680.0, 480.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if !net.objects.is_empty() {
                        ui.label(tr("Petri object"));
                        let label = |o: ObjectId| net.object_path(o);
                        crate::tools_ui::field(ui, |ui| {
                            crate::tools_ui::dropdown("code-object")
                                .selected_text(shown.object.map_or(whole.to_owned(), label))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut shown.object, None, whole);
                                    for o in (0..net.objects.len()).map(object_id) {
                                        ui.selectable_value(&mut shown.object, Some(o), label(o));
                                    }
                                });
                        });
                    }
                    if ui.button(tr("Copy")).clicked() {
                        ui.ctx().copy_text(code.clone());
                        copied = true;
                    }
                });
                ui.weak(trf!(
                    "Rust, for {library}, the library of this program.",
                    library = "petri-core"
                ));
                ui.separator();
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut text = code.as_str();
                        ui.add(
                            egui::TextEdit::multiline(&mut text)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .frame(egui::Frame::NONE),
                        );
                    });
            });
        self.code = open.then_some(shown);
        if copied {
            self.info(tr("The code is copied."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use petri_core::{Symbol, Template};

    /// The code of [`model`], as it was generated: compiled here, so that it is known to be Rust.
    #[allow(clippy::all, dead_code, unreachable_pub)]
    mod example {
        pub(super) mod whole {
            include!("code_example_net.rs");
        }
        pub(super) mod source {
            include!("code_example_source.rs");
        }
        pub(super) mod desk {
            include!("code_example_desk.rs");
        }
    }

    /// A source and a desk ×3 with a cashier in it; every kind of arc and field.
    fn model() -> Net {
        let mut net = Net::new("Shop");
        let source = net.add_object("Source", 0);
        let desk = net.add_object("Service desk", 3);
        let cashier = net.add_object("Цех \"1\"", 1);
        net[desk].count = 3;
        net[cashier].parent = Some(desk);
        let queue = net.add_place("Queue", 4);
        net[queue].object = Some(source);
        let on = net.add_place("On", 2);
        let done = net.add_place("Оброблено", 0);
        let taken = net.add_place("", 0);
        let paid = net.add_place("in", 0);
        net[taken].reference = Some(queue);
        net[paid].reference = Some(done);
        for p in [on, done, taken] {
            net[p].object = Some(desk);
        }
        net[paid].object = Some(cashier);
        net.symbols = [("mean time", 5.0), ("n", 2.0)]
            .map(|(name, value)| Symbol {
                name: name.into(),
                value,
            })
            .into();

        let arrive = net.add_transition("Arrive", 0);
        net[arrive].object = Some(source);
        net[arrive].delay = Delay::Exponential { mean: 1.0 };
        net.add_output(arrive, queue, 1);
        let serve = net.add_transition("Serve", 1);
        net[serve].object = Some(desk);
        net[serve].delay = Delay::Uniform {
            mean: 5.0,
            spread: 1.5,
        };
        net[serve].symbols.delay = Some("mean time".into());
        net[serve].channels = Some(2);
        net[serve].symbols.channels = Some("n".into());
        net.add_input(taken, serve, 1, "standard");
        net.add_input(on, serve, 1, "hold");
        net.add_output(serve, done, 2);
        let last = net.arcs.len() - 1;
        net.arcs[last].weight_symbol = Some("n".into());
        let pay = net.add_transition("Pay", 0);
        net[pay].object = Some(cashier);
        net[pay].delay = Delay::Empirical {
            points: vec![[0.0, 0.0], [2.0, 1.0]],
        };
        net[pay].probability = 0.5;
        net.add_input(paid, pay, 1, "standard");
        net.add_input(paid, pay, 5, "inhibitor");
        net
    }

    fn check(name: &str, code: &str, kept: &str) {
        if std::env::var_os("UPDATE_CODE_EXAMPLES").is_some() {
            let path = format!("{}/src/{name}", env!("CARGO_MANIFEST_DIR"));
            std::fs::write(path, code).unwrap();
            return;
        }
        assert_eq!(code, kept.replace("\r\n", "\n"), "{name}");
    }

    /// The files are what is generated; to write them anew after a change of the generator, run
    /// the test with `UPDATE_CODE_EXAMPLES=1`.
    #[test]
    fn the_examples_are_the_code_of_the_model() {
        let net = model();
        let of = |o| function(&net, o);
        check(
            "code_example_net.rs",
            &of(None),
            include_str!("code_example_net.rs"),
        );
        check(
            "code_example_source.rs",
            &of(Some(ObjectId(0))),
            include_str!("code_example_source.rs"),
        );
        check(
            "code_example_desk.rs",
            &of(Some(ObjectId(1))),
            include_str!("code_example_desk.rs"),
        );
    }

    /// The net without its symbols, whose values are in it.
    fn plain() -> Net {
        let mut net = model();
        net.symbols.clear();
        for t in &mut net.transitions {
            t.symbols = petri_core::TransitionSymbols::default();
        }
        for a in &mut net.arcs {
            a.weight_symbol = None;
        }
        net
    }

    #[test]
    fn the_code_builds_the_same_net() {
        assert_eq!(example::whole::create_shop(5.0, 2.0), plain());
        // The objects one by one, joined by the place the one gives to the other.
        let mut net = Net::new("Shop");
        let source = example::source::create_source(&mut net);
        let desk = example::desk::create_service_desk(&mut net, source.queue, 5.0, 2.0);
        assert_eq!(net[desk.serve].channels, Some(2));
        assert_eq!(net[desk.цех_1].parent, Some(desk.object));
        assert_eq!(net, plain());
    }

    #[test]
    fn parameters_of_the_template_are_arguments() {
        let mut net = Net::new("n");
        let desk = net.add_object("Net", 0);
        let on = net.add_place("type", 1);
        let serve = net.add_transition("2 go", 0);
        net[on].object = Some(desk);
        net[on].role = Some(4);
        net[serve].object = Some(desk);
        net[serve].role = Some(7);
        net.templates.push(Template {
            name: "Desk".into(),
            net: Net::new("Desk"),
            inputs: Vec::new(),
            parameters: [
                ("Mean", ParameterTarget::Delay { transition: 7 }),
                ("On", ParameterTarget::Tokens { place: 4 }),
            ]
            .map(|(name, target)| Parameter {
                name: name.into(),
                target,
                objects: Vec::new(),
            })
            .into(),
        });
        net[desk].template = Some("Desk".into());
        let code = function(&net, Some(desk));
        // Names that Rust or the imports have are changed.
        for part in [
            "-> ObjectNet {",
            "on: u64",
            "mean: f64",
            "let type_2 = net.add_place(\"type\", on);",
            "let transition_2_go = ",
            ".delay = Delay::Constant { value: mean };",
        ] {
            assert!(code.contains(part), "{part} in {code}");
        }
    }

    #[test]
    fn the_window_opens_for_the_object_selected() {
        let mut app = App::default();
        app.net = model();
        let object = Some(ObjectId(1));
        app.selection = [Selection::Object(ObjectId(1))].into();
        app.open_code();
        assert_eq!(app.code, Some(Shown { object }));
        app.selection.clear();
        app.open_code();
        assert_eq!(app.code, Some(Shown { object: None }));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.code_window(ui.ctx()));
        output.textures_delta.clear();
        assert!(app.code.is_some(), "it stays open");
    }
}
