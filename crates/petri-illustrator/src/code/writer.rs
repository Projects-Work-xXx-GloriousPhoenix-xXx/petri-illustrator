//! The function that builds an object, written out.

use super::names::{Names, camel, snake};
use super::of;
use crate::diagram::{place_id, transition_id};
use petri_core::{
    Arc, Delay, Direction, Net, ObjectId, Parameter, ParameterTarget, PlaceId, TransitionId,
};
use std::collections::HashMap;
use std::fmt::Write as _;

pub(super) fn object_id(i: usize) -> ObjectId {
    ObjectId(u32::try_from(i).unwrap_or(u32::MAX))
}

/// An argument of the function: a symbol of the net or a parameter of the object's template.
struct Argument {
    pub(super) source: String,
    pub(super) name: String,
    /// The type of the fields it sets; `f64` if they are of different types.
    kind: &'static str,
}

struct Writer<'a> {
    pub(super) net: &'a Net,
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
    pub(super) fn field(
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

    pub(super) fn delay(&mut self, i: usize) -> String {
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
    pub(super) fn transition(&mut self, i: usize, name: &str, out: &mut String) {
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
        if !t.by_colour.is_empty() {
            let own: Vec<String> = (t.by_colour.iter())
                .map(|(colour, own)| {
                    let delay = own.delay.as_ref().map(|delay| {
                        // As written in the source, but for the list of points.
                        format!("Delay::{delay:?}").replace("points: [", "points: vec![")
                    });
                    format!(
                        "({colour:?}.into(), ColourValues {{ delay: {}, priority: {} }})",
                        delay.map_or("None".to_owned(), |d| format!("Some({d})")),
                        own.priority
                            .map_or("None".to_owned(), |p| format!("Some({p})")),
                    )
                })
                .collect();
            let open = format!("    net[{name}].by_colour = [");
            let _ = writeln!(out, "{}", listed(&open, &own, "].into();", "    ", 100));
        }
        #[allow(clippy::float_cmp)]
        if t.probability != 1.0 || t.symbols.probability.is_some() {
            let symbol = t.symbols.probability.as_ref();
            let probability = self.field(None, symbol, "f64", format!("{:?}", t.probability));
            let _ = writeln!(out, "    net[{name}].probability = {probability};");
        }
    }
}

/// A map by the names of colours: `[("red".into(), 2)].into()`.
fn by_name<T: std::fmt::Display>(of: &std::collections::BTreeMap<String, T>) -> String {
    let items: Vec<String> = (of.iter())
        .map(|(name, n)| format!("({name:?}.into(), {n})"))
        .collect();
    format!("[{}].into()", items.join(", "))
}

/// The lines that give the net the colours of tokens it lacks: those that the nodes are about, or
/// `all`.
fn colours(
    net: &Net,
    places: &[PlaceId],
    transitions: &[TransitionId],
    arcs: &[&Arc],
    all: bool,
) -> String {
    let used = |name: &str| {
        all || (places.iter()).any(|&p| net[p].coloured.contains_key(name))
            || (transitions.iter()).any(|&t| net[t].by_colour.contains_key(name))
            || arcs.iter().any(|a| a.colours.of.contains_key(name))
    };
    let items: Vec<String> = (net.colours.iter().filter(|c| used(&c.name)))
        .map(|c| format!("({:?}, {:?})", c.name, c.color.0))
        .collect();
    if items.is_empty() {
        return String::new();
    }
    let list = listed("    for (name, color) in [", &items, "] {", "    ", 100);
    format!(
        "{list}
        if net.colour(name).is_none() {{
            let name = name.to_owned();
            net.colours.push(TokenColour {{ name, color: Rgb(color) }});
        }}
    }}\n\n"
    )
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
        body += &colours(net, &places, &transitions, &arcs, object.is_none());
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
            if !place.coloured.is_empty() {
                let name = &place_names[p];
                let _ = writeln!(
                    body,
                    "    net[{name}].coloured = {};",
                    by_name(&place.coloured)
                );
            }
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
                if !arc.colours.is_empty() {
                    body += "    if let Some(arc) = net.arcs.last_mut() {\n";
                    if arc.colours.any {
                        body += "        arc.colours.any = true;\n";
                    }
                    if !arc.colours.of.is_empty() {
                        let of = by_name(&arc.colours.of);
                        let _ = writeln!(body, "        arc.colours.of = {of};");
                    }
                    body += "    }\n";
                }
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
    if body.contains(" Delay::") || body.contains("(Delay::") {
        used.push("Delay");
    }
    if body.contains(" ColourValues ") {
        used.insert(0, "ColourValues");
    }
    used.push("Net");
    if body.contains("(TokenColour ") {
        used.extend(["Rgb", "TokenColour"]);
    }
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
