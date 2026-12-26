//! More of what the MCP tools do: conditions to stop a run at, the reachability tree, making
//! Petri objects of the repeats in a net, and the code of an object.

#[cfg(test)]
mod tests;

use crate::app::App;
use crate::diagram::Node;
use crate::mcp::Output;
use crate::mcp_tools::{Batch, names, place_name, required, revision, text, transition_name};
use crate::repeats::{Found, Problem};
use crate::{diagram, repeats};
use petri_core::{
    Condition, Direction, Group, Measure, Net, ObjectId, OfColour, PlaceId, Quantity, Sign, Test,
    TransitionId,
};
use petri_sim::{After, OMEGA, ReachabilityTree};
use serde_json::{Map, Value, json};

/// How a condition is written, for the descriptions of the tools.
pub(crate) const CONDITION: &str = "A comparison {\"what\": \"tokens\", \"of\": place, \"is\": \
\">=\", \"value\": 3}, {\"what\": \"ended\", \"of\": transition, ...} (how many of its firings \
have ended), {\"what\": \"firing\", \"of\": transition, ...} (how many are in progress now) or \
{\"what\": \"time\", ...}; `than` in place of `value` compares with another of them, not the \
time: {\"what\": \"tokens\", \"of\": place, \"colour\": \"red\", \"is\": \">=\", \"than\": {\"what\": \
\"tokens\", \"of\": place, \"colour\": \"blue\"}}; `colour`, the name of a token colour or \"plain\", \
counts only the tokens of that colour, or the firings with them (of a transition that takes any \
colour); `is` is one of >=, <=, =, !=, >, <. Or a group of \
conditions, groups among them: {\"all\": [...]} or {\"any\": [...]}.";

fn sign(s: &str) -> Result<Sign, String> {
    Ok(match s {
        ">=" | "≥" => Sign::AtLeast,
        "<=" | "≤" => Sign::AtMost,
        "=" | "==" => Sign::Equal,
        "!=" | "≠" => Sign::NotEqual,
        ">" => Sign::More,
        "<" => Sign::Less,
        other => return Err(format!("unknown sign `{other}`: >=, <=, =, !=, > or <")),
    })
}

/// The sign as [`sign`] reads it.
fn sign_text(s: Sign) -> &'static str {
    match s {
        Sign::AtLeast => ">=",
        Sign::AtMost => "<=",
        Sign::Equal => "=",
        Sign::NotEqual => "!=",
        Sign::More => ">",
        Sign::Less => "<",
    }
}

/// The `colour` of a comparison: tokens, or firings, of that colour only.
fn colour(v: &Value, what: Quantity, net: &Net) -> Result<OfColour, String> {
    let Some(name) = text(v, "colour") else {
        return Ok(OfColour::All);
    };
    match what {
        Quantity::Tokens(_) => {}
        Quantity::Ended(t) | Quantity::Firing(t)
            if (net.arcs.iter())
                .any(|a| a.transition == t && a.direction == Direction::Input && a.colours.any) => {
        }
        Quantity::Ended(_) | Quantity::Firing(_) => {
            return Err(
                "`colour` of firings needs a transition that takes tokens of any colour".to_owned(),
            );
        }
        Quantity::Unset | Quantity::Time => return Err("the time has no `colour`".to_owned()),
    }
    if net.colour(name).is_some() {
        Ok(OfColour::Colour(name.to_owned()))
    } else if name == "plain" {
        Ok(OfColour::Plain)
    } else {
        Err(format!("the net has no token colour `{name}`"))
    }
}

/// What a side of a comparison looks at.
fn measure(v: &Value, net: &Net, batch: &Batch) -> Result<Measure, String> {
    let kind = required(v, "what")?;
    let what = match kind {
        "time" => Quantity::Time,
        "tokens" => {
            let place = diagram::place_id(batch.place(net, required(v, "of")?)?);
            Quantity::Tokens(net.resolve(place))
        }
        "ended" | "firing" => match batch.item(net, required(v, "of")?)?.node() {
            Some(Node::Transition(t)) if kind == "ended" => Quantity::Ended(t),
            Some(Node::Transition(t)) => Quantity::Firing(t),
            _ => return Err(format!("`of` of `{kind}` must be a transition")),
        },
        other => {
            return Err(format!(
                "unknown quantity `{other}`: tokens, ended, firing or time (or a group: all, any)"
            ));
        }
    };
    let colour = colour(v, what, net)?;
    Ok(Measure { what, colour })
}

/// A side of a comparison as [`measure`] reads it.
fn describe_measure(side: &Measure) -> Value {
    let (what, of) = match side.what {
        Quantity::Unset => ("unset", None),
        Quantity::Time => ("time", None),
        Quantity::Tokens(p) => ("tokens", Some(format!("p{}", p.0))),
        Quantity::Ended(t) => ("ended", Some(format!("t{}", t.0))),
        Quantity::Firing(t) => ("firing", Some(format!("t{}", t.0))),
    };
    let mut v = json!({ "what": what });
    if let Some(of) = of {
        v["of"] = json!(of);
    }
    match &side.colour {
        OfColour::All => {}
        OfColour::Plain => v["colour"] = json!("plain"),
        OfColour::Colour(name) => v["colour"] = json!(name),
    }
    v
}

fn condition(v: &Value, net: &Net, batch: &Batch) -> Result<Condition, String> {
    for (field, any) in [("all", false), ("any", true)] {
        if let Some(list) = v.get(field) {
            let of = list
                .as_array()
                .filter(|l| !l.is_empty())
                .ok_or_else(|| format!("`{field}` must be a list of conditions, not empty"))?
                .iter()
                .map(|c| condition(c, net, batch))
                .collect::<Result<_, _>>()?;
            return Ok(Condition::Group(Group { any, of }));
        }
    }
    let left = measure(v, net, batch)?;
    let sign = sign(required(v, "is")?)?;
    if let Some(than) = v.get("than").filter(|than| !than.is_null()) {
        let than = measure(than, net, batch)?;
        if [&left, &than]
            .iter()
            .any(|side| side.what == Quantity::Time)
        {
            return Err("the time is compared with a number only: give `value`".to_owned());
        }
        return Ok(Condition::Test(Test {
            left,
            sign,
            value: 0.0,
            than: Some(than),
        }));
    }
    let value = v
        .get("value")
        .and_then(Value::as_f64)
        .ok_or("a condition needs a number in `value`, or in `than` what to compare with")?;
    Ok(Condition::Test(Test {
        left,
        sign,
        value,
        than: None,
    }))
}

/// Reads a condition (see [`CONDITION`]); null is no condition.
pub(crate) fn stop_condition(v: &Value, net: &Net, batch: &Batch) -> Result<Group, String> {
    if v.is_null() {
        return Ok(Group::default());
    }
    Ok(match condition(v, net, batch)? {
        Condition::Group(group) => group,
        test @ Condition::Test(_) => Group {
            any: false,
            of: vec![test],
        },
    })
}

/// The condition as [`stop_condition`] reads it; null if there is none.
pub(crate) fn describe_condition(group: &Group) -> Value {
    if group.is_empty() {
        return Value::Null;
    }
    let of: Vec<Value> = (group.of.iter())
        .map(|c| match c {
            Condition::Group(g) => describe_condition(g),
            Condition::Test(test) => {
                let mut v = describe_measure(&test.left);
                v["is"] = json!(sign_text(test.sign));
                match &test.than {
                    Some(than) => v["than"] = describe_measure(than),
                    None => v["value"] = json!(test.value),
                }
                v
            }
        })
        .collect();
    json!({ if group.any { "any" } else { "all" }: of })
}

/// The condition a run is to stop at: given in the call, or `saved` with the net.
pub(crate) fn until(args: &Value, net: &Net) -> Result<Option<Group>, String> {
    let group = match args.get("until") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) if s == "saved" => {
            if net.stop_when.is_empty() {
                return Err("the net has no condition saved: give one in `until`".to_owned());
            }
            net.stop_when.clone()
        }
        Some(v) => stop_condition(v, net, &Batch::new(net, false))?,
    };
    if !group.is_complete() {
        return Err("the condition is not complete: some comparison has nothing chosen".to_owned());
    }
    Ok(Some(group))
}

fn count(n: u64) -> Value {
    if n == OMEGA { json!("ω") } else { json!(n) }
}

/// The parts of `net` built as `items` of the call.
fn found(net: &Net, registry: &petri_core::ArcKindRegistry, args: &Value) -> Result<Found, String> {
    let batch = Batch::new(net, false);
    let nodes = names(args, "items")?
        .iter()
        .map(|name| {
            batch
                .item(net, name)?
                .node()
                .ok_or_else(|| format!("`{name}` is not a place or a transition"))
        })
        .collect::<Result<Vec<Node>, String>>()?;
    let problems = diagram::unfinished(net, registry, &nodes);
    if !nodes.is_empty() && !problems.is_empty() {
        return Err(format!(
            "these nodes cannot be a Petri object: {}",
            problems.join("; ")
        ));
    }
    repeats::find(net, &nodes).map_err(|problem| {
        match problem {
            Problem::NoTransitions => "`items` must have transitions of one part of the net",
            Problem::InObject => "some of `items` are in a Petri object already",
            Problem::Apart => "`items` are not connected with each other",
        }
        .to_owned()
    })
}

/// The ids and the names of the nodes of `net` that are not reference places.
fn full_names(net: &Net) -> Vec<(String, String)> {
    let places = (0..net.places.len())
        .filter(|&i| net.places[i].reference.is_none())
        .map(|i| (format!("p{i}"), place_name(net, i)));
    let transitions =
        (0..net.transitions.len()).map(|i| (format!("t{i}"), transition_name(net, i)));
    places.chain(transitions).collect()
}

fn place_ids(places: &[PlaceId]) -> Vec<String> {
    places.iter().map(|p| format!("p{}", p.0)).collect()
}

fn transition_ids(transitions: &[TransitionId]) -> Vec<String> {
    transitions.iter().map(|t| format!("t{}", t.0)).collect()
}

impl App {
    pub(crate) fn tool_tree(&self, args: &Value) -> Result<Output, String> {
        let flag = |field: &str| args.get(field).and_then(Value::as_bool).unwrap_or(false);
        let most = args.get("most").and_then(Value::as_u64).unwrap_or(100);
        let most = usize::try_from(most.clamp(1, 2000)).unwrap_or(2000);
        let net = self.document();
        let mut tree = ReachabilityTree::new(&net, &self.registry, flag("priorities"))
            .map_err(|e| format!("the net cannot run: {e}"))?;
        tree.open_levels(most, &self.registry)
            .map_err(|e| e.to_string())?;

        let real: Vec<usize> = (0..net.places.len())
            .filter(|&i| net.places[i].reference.is_none())
            .collect();
        let tokens = |node: usize, i: usize| tree.tokens(node, diagram::place_id(i));
        let nodes: Vec<Value> = (tree.nodes().iter().enumerate())
            .map(|(n, node)| {
                let marking: Map<String, Value> = (real.iter())
                    .filter_map(|&i| {
                        let copies = tokens(n, i);
                        if tree.tokens_of(n, diagram::place_id(i), 0).is_some() {
                            let held = |copy: usize| -> Map<String, Value> {
                                (0..=net.colours.len())
                                    .filter_map(|kind| {
                                        let of = tree.tokens_of(n, diagram::place_id(i), kind)?;
                                        let name = crate::mcp_tools::colours::kind_name(&net, kind);
                                        (of[copy] > 0).then(|| (name.to_owned(), count(of[copy])))
                                    })
                                    .collect()
                            };
                            let value = match copies.len() {
                                1 => json!(held(0)),
                                many => json!((0..many).map(held).collect::<Vec<_>>()),
                            };
                            return (copies.iter().any(|&n| n > 0))
                                .then(|| (format!("p{i}"), value));
                        }
                        let value = match copies {
                            [one] => count(*one),
                            many => json!(many.iter().map(|&n| count(n)).collect::<Vec<_>>()),
                        };
                        (copies.iter().any(|&n| n > 0)).then(|| (format!("p{i}"), value))
                    })
                    .collect();
                let mut v = json!({ "id": n, "marking": marking });
                if let (Some(parent), Some((t, copies))) = (node.parent, node.by) {
                    v["parent"] = json!(parent);
                    v["by"] = json!(format!("t{}", t.0));
                    if copies > 1 {
                        v["copies_that_could"] = json!(copies);
                    }
                }
                match node.after {
                    After::Children => {}
                    After::Dead => v["dead"] = json!(true),
                    After::More => v["more"] = json!(true),
                    After::Again(first) => v["same_as"] = json!(first),
                }
                v
            })
            .collect();
        let ids = |wanted: &dyn Fn(After) -> bool| -> Vec<usize> {
            (tree.nodes().iter().enumerate())
                .filter(|(_, n)| wanted(n.after))
                .map(|(i, _)| i)
                .collect()
        };
        let places: Map<String, Value> = (real.iter())
            .map(|&i| {
                let most = (0..tree.nodes().len())
                    .flat_map(|n| tokens(n, i).iter().copied())
                    .max();
                let row = json!({
                    "name": place_name(&net, i),
                    "most_tokens": count(most.unwrap_or(0)),
                });
                (format!("p{i}"), row)
            })
            .collect();
        let transitions: Map<String, Value> = (0..net.transitions.len())
            .map(|i| {
                let id = diagram::transition_id(i);
                let fires = (tree.nodes().iter()).any(|n| n.by.is_some_and(|(t, _)| t == id));
                let row = json!({ "name": transition_name(&net, i), "fires": fires });
                (format!("t{i}"), row)
            })
            .collect();
        let again = ids(&|a| matches!(a, After::Again(_))).len();
        let mut result = json!({
            "whole": tree.is_whole(),
            "nodes_count": nodes.len(),
            "markings_count": nodes.len() - again,
            "dead": ids(&|a| a == After::Dead),
            "places": places,
            "transitions": transitions,
        });
        if !tree.is_whole() {
            result["note"] = json!(
                "The tree goes on from the nodes with `more`: what is said here is only of the \
                 part made. Give a larger `most` to see further."
            );
        } else if !tree.finds_unbounded() {
            result["note"] = json!("The tree is whole.");
        }
        if !flag("summary") {
            result["nodes"] = json!(nodes);
        }
        Ok(Output::Json(result))
    }

    pub(crate) fn tool_find_repeats(&self, args: &Value) -> Result<Output, String> {
        let net = self.document();
        let found = found(&net, &self.registry, args)?;
        let ticks = vec![true; found.parts.len()];
        let parts: Vec<Value> = (found.parts.iter().enumerate())
            .map(|(i, part)| {
                let mut v = json!({
                    "number": i + 1,
                    "transitions": transition_ids(&part.transitions),
                    "names": part.transitions.iter()
                        .map(|t| transition_name(&net, t.0 as usize)).collect::<Vec<_>>(),
                    "places": place_ids(&part.places),
                });
                if i == found.sample {
                    v["sample"] = json!(true);
                }
                v
            })
            .collect();
        let outside: Vec<PlaceId> = (found.parts[found.sample].places.iter())
            .zip(found.outside())
            .filter_map(|(&p, out)| out.then_some(p))
            .collect();
        Ok(Output::Json(json!({
            "parts": parts,
            "parameters": found.varying_names(&net, &ticks),
            "sample_places_outside": place_ids(&outside),
            "revision": revision(&net),
        })))
    }

    pub(crate) fn tool_make_repeats(&mut self, args: &Value) -> Result<Output, String> {
        self.check_revision(args)?;
        let mut document = self.document();
        let found = found(&document, &self.registry, args)?;
        let mut ticks = vec![true; found.parts.len()];
        if let Some(leave) = args.get("leave").filter(|v| !v.is_null()) {
            for n in leave
                .as_array()
                .ok_or("`leave` must be a list of numbers of parts")?
            {
                let i = (n.as_u64())
                    .and_then(|n| usize::try_from(n).ok()?.checked_sub(1))
                    .filter(|&i| i < ticks.len())
                    .ok_or_else(|| format!("no part {n}: there are {}", ticks.len()))?;
                if i == found.sample {
                    return Err(format!("part {n} is `items` itself: it cannot be left out"));
                }
                ticks[i] = false;
            }
        }
        let name = text(args, "name").map_or("Object", str::trim);
        if name.is_empty() {
            return Err("`name` must not be empty".to_owned());
        }
        let before = full_names(&document);
        let objects = repeats::convert(&mut document, &found, &ticks, name);
        crate::templates::derive_all(&mut document);
        document.validate(&self.registry).map_err(|e| {
            format!("the result would not be a valid net: {e}. Nothing was changed.")
        })?;
        let template = (objects.first())
            .and_then(|o| document.objects[o.0 as usize].template.clone())
            .ok_or("no object could be made of these nodes")?;
        let parameters: Vec<String> = (document.template(&template).iter())
            .flat_map(|t| t.parameters.iter().map(|p| p.name.clone()))
            .collect();
        let made: Vec<Value> = (objects.iter())
            .map(|o| {
                let object = &document.objects[o.0 as usize];
                json!({ "id": format!("o{}", o.0), "name": object.name })
            })
            .collect();
        // Nodes that are not references keep their order, so they are told apart by it.
        let renamed: Vec<Value> = (before.iter().zip(full_names(&document)))
            .filter(|((_, was), (_, now))| was != now)
            .map(|((_, was), (id, now))| json!({ "was": was, "id": id, "name": now }))
            .collect();
        self.replace_document(document);
        Ok(Output::Json(json!({
            "template": template,
            "parameters": parameters,
            "objects": made,
            "renamed": renamed,
            "revision": revision(&self.document()),
            "note": "Ids of places and arcs may have changed: read the net again with get_model.",
        })))
    }

    pub(crate) fn tool_code(&self, args: &Value) -> Result<Output, String> {
        let net = self.document();
        let object = text(args, "object")
            .map(|name| Batch::new(&net, false).object(&net, name))
            .transpose()?
            .and_then(|i| u32::try_from(i).ok())
            .map(ObjectId);
        if net.transitions.is_empty() && net.places.is_empty() {
            return Err("the net is empty".to_owned());
        }
        Ok(Output::Json(json!({
            "language": "rust",
            "crate": "petri-core",
            "code": crate::code::function(&net, object),
        })))
    }
}
