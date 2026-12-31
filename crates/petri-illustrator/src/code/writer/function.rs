//! The function that builds an object, written out.

use super::{Writer, belong, listed, object_id};
use crate::code::names::{Names, camel, snake};
use crate::code::{colours, numbers};
use crate::diagram::{place_id, transition_id};
use petri_core::{Arc, Direction, Net, ObjectId, ParameterTarget, PlaceId, TransitionId};
use std::collections::HashMap;
use std::fmt::Write as _;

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
        body += &colours::list(net, &places, &transitions, &arcs, object.is_none());
        for &o in &objects {
            let made = &net.objects[o.0 as usize];
            let name = &object_names[&o];
            let _ = writeln!(
                body,
                "    let {name} = net.add_object({:?}, {});",
                made.name, made.priority
            );
            if made.count != 1 || made.count_symbol.is_some() {
                let symbol = made.count_symbol.as_ref();
                let count = w.field(None, symbol, "u32", made.count.to_string());
                let _ = writeln!(body, "    net[{name}].count = {count};");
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
            body += &numbers::of_place(place, &place_names[p]);
            if !place.coloured.is_empty() {
                let name = &place_names[p];
                let _ = writeln!(
                    body,
                    "    net[{name}].coloured = {};",
                    colours::by_name(&place.coloured)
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
                if net.places[p.0 as usize].next_copy {
                    let _ = writeln!(body, "    net[{}].next_copy = true;", place_names[p]);
                }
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
            let place_of = |p: PlaceId| {
                let real = net.resolve(p);
                place_names.get(&p).or(place_names.get(&real)).cloned()
            };
            if let Some(per_unit) = &tr.per_unit {
                let symbol = tr.symbols.per_unit.as_ref();
                let factor = w.field(None, symbol, "f64", format!("{:?}", per_unit.factor));
                body += &numbers::of_transition(tr, name, &factor, &place_of);
            }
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
                let puts_all = arc.direction == Direction::Output && arc.is_all();
                let number = numbers::of_arc(arc, &place_of);
                if puts_all || !arc.colours.is_empty() || !number.is_empty() {
                    body += "    if let Some(arc) = net.arcs.last_mut() {\n";
                    if puts_all {
                        let _ = writeln!(body, "        arc.kind = {:?}.to_owned();", arc.kind);
                    }
                    body += &number;
                    if arc.colours.any {
                        body += "        arc.colours.any = true;\n";
                    }
                    if !arc.colours.of.is_empty() {
                        let of = colours::by_name(&arc.colours.of);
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
    for name in ["NumberSource", "Numbers", "PerUnit", "TakenFirst"] {
        if [" ", "("].iter().any(|c| {
            body.contains(&format!("{c}{name}::")) || body.contains(&format!("{c}{name} {{"))
        }) {
            used.push(name);
        }
    }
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
    let mut names = names.to_vec();
    names.sort_unstable();
    match names[..] {
        [one] => format!("use petri_core::{one};\n"),
        _ => format!("use petri_core::{{{}}};\n", names.join(", ")),
    }
}
