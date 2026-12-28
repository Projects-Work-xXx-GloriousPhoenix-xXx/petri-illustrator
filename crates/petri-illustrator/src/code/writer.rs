//! The parts of the function that builds an object: names, arguments, values.

mod function;

pub(crate) use function::function;

use super::names::{Names, snake};
use super::of;
use petri_core::{Arc, Delay, Net, ObjectId, Parameter, ParameterTarget};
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
        out.push_str(&super::colours::of_transition(t, name));
        let parameter = self.parameter(
            t.object,
            |x| matches!(x, ParameterTarget::Probability { transition } if Some(*transition) == t.role),
        );
        #[allow(clippy::float_cmp)]
        if t.probability != 1.0 || t.symbols.probability.is_some() || parameter.is_some() {
            let symbol = t.symbols.probability.as_ref();
            let probability = self.field(parameter, symbol, "f64", format!("{:?}", t.probability));
            let _ = writeln!(out, "    net[{name}].probability = {probability};");
        }
    }
}

/// `items` in `open` and `close`: in one line of `room` letters if they fit, else a line each.
pub(super) fn listed(
    open: &str,
    items: &[String],
    close: &str,
    indent: &str,
    room: usize,
) -> String {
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
