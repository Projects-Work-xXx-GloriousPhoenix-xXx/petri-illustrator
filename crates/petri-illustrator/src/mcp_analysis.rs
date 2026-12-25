//! More of what the MCP tools do: conditions to stop a run at, the reachability tree, making
//! Petri objects of the repeats in a net, and the code of an object.

use petri_core::{Condition, Group, Net, ObjectId, PlaceId, Quantity, Sign, Test, TransitionId};
use petri_sim::{After, OMEGA, ReachabilityTree};
use serde_json::{Map, Value, json};

use crate::app::App;
use crate::diagram::{self, Node};
use crate::mcp::Output;
use crate::mcp_tools::{Batch, names, place_name, required, revision, text, transition_name};
use crate::repeats::{self, Found, Problem};

/// How a condition is written, for the descriptions of the tools.
pub(crate) const CONDITION: &str = "A comparison {\"what\": \"tokens\", \"of\": place, \"is\": \
\">=\", \"value\": 3}, {\"what\": \"ended\", \"of\": transition, ...} (how many of its firings \
have ended) or {\"what\": \"time\", ...}; `is` is one of >=, <=, =, !=, >, <. Or a group of \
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
    let what = match required(v, "what")? {
        "time" => Quantity::Time,
        "tokens" => {
            let place = diagram::place_id(batch.place(net, required(v, "of")?)?);
            Quantity::Tokens(net.resolve(place))
        }
        "ended" => match batch.item(net, required(v, "of")?)?.node() {
            Some(Node::Transition(t)) => Quantity::Ended(t),
            _ => return Err("`of` of `ended` must be a transition".to_owned()),
        },
        other => {
            return Err(format!(
                "unknown quantity `{other}`: tokens, ended or time (or a group: all, any)"
            ));
        }
    };
    let value = v
        .get("value")
        .and_then(Value::as_f64)
        .ok_or("`value` of a condition must be a number")?;
    Ok(Condition::Test(Test {
        what,
        sign: sign(required(v, "is")?)?,
        value,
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
                let (what, of) = match test.what {
                    Quantity::Unset => ("unset", None),
                    Quantity::Time => ("time", None),
                    Quantity::Tokens(p) => ("tokens", Some(format!("p{}", p.0))),
                    Quantity::Ended(t) => ("ended", Some(format!("t{}", t.0))),
                };
                let mut v =
                    json!({ "what": what, "is": sign_text(test.sign), "value": test.value });
                if let Some(of) = of {
                    v["of"] = json!(of);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_tools::tests::call;
    use crate::repeats::tests::{meaning, shop};

    /// Source → Make (2 h) → Done → Pack (1 h) → Out, with one part to make from.
    fn made() -> App {
        let mut app = App::default();
        call(
            &mut app,
            "edit_model",
            json!({ "operations": [
                { "op": "add_place", "key": "$s", "name": "Source", "tokens": 5, "x": 0, "y": 0 },
                { "op": "add_place", "key": "$d", "name": "Done", "x": 200, "y": 0 },
                { "op": "add_place", "key": "$o", "name": "Out", "x": 400, "y": 0 },
                { "op": "add_transition", "key": "$m", "name": "Make", "x": 100, "y": 0, "delay": 2, "channels": 1 },
                { "op": "add_transition", "key": "$p", "name": "Pack", "x": 300, "y": 0, "delay": 1, "channels": 1 },
                { "op": "add_arc", "from": "$s", "to": "$m" },
                { "op": "add_arc", "from": "$m", "to": "$d" },
                { "op": "add_arc", "from": "$d", "to": "$p", "weight": 2 },
                { "op": "add_arc", "from": "$p", "to": "$o" },
            ] }),
        )
        .unwrap();
        app
    }

    #[test]
    fn a_simulation_stops_when_a_condition_comes_true() {
        let mut app = made();
        let packed = json!({ "what": "ended", "of": "Pack", "is": ">=", "value": 2 });
        let run = |app: &mut App, until: Value, runs: u32| {
            call(
                app,
                "simulate_model",
                json!({ "time": 100, "until": until, "runs": runs }),
            )
        };
        // Four made at 8, packed at 9.
        let result = run(&mut app, packed.clone(), 1).unwrap();
        assert_eq!(
            result["until"],
            json!({ "came_true_in_runs": 1, "at": 9.0 })
        );
        assert_eq!(result["places"][2]["tokens_at_end"], 2);
        let result = run(&mut app, packed.clone(), 3).unwrap();
        assert_eq!(result["until"]["at"], json!({ "mean": 9.0, "sd": 0.0 }));
        // Never: the run ends at its time.
        let never =
            json!({ "all": [packed, { "what": "tokens", "of": "Out", "is": ">", "value": 9 }] });
        let result = run(&mut app, never, 1).unwrap();
        assert_eq!(result["until"], json!({ "came_true_in_runs": 0 }));
        // True from the start.
        let start = json!({ "what": "tokens", "of": "Source", "is": "=", "value": 5 });
        assert_eq!(run(&mut app, start, 1).unwrap()["until"]["at"], 0.0);
        for (wrong, why) in [
            (
                json!({ "what": "tokens", "of": "Nowhere", "is": "=", "value": 1 }),
                "Nowhere",
            ),
            (
                json!({ "what": "ended", "of": "Out", "is": "=", "value": 1 }),
                "transition",
            ),
            (json!({ "what": "time", "is": "~", "value": 1 }), "sign"),
            (json!({ "any": [] }), "not empty"),
            (json!("saved"), "no condition saved"),
        ] {
            let error = run(&mut app, wrong, 1).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
    }

    #[test]
    fn a_condition_is_kept_with_the_net() {
        let mut app = made();
        let condition = json!({ "any": [
            { "what": "tokens", "of": "p1", "is": ">=", "value": 2.0 },
            { "all": [
                { "what": "time", "is": ">", "value": 50.0 },
                { "what": "ended", "of": "t1", "is": "!=", "value": 0.0 },
            ] },
        ] });
        let set = |app: &mut App, c: &Value| {
            let ops = json!({ "operations": [{ "op": "set_stop_condition", "condition": c }] });
            call(app, "edit_model", ops).unwrap();
        };
        set(&mut app, &condition);
        let model = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(model["stop_when"], condition);
        let args = json!({ "time": 100, "until": "saved" });
        let run = call(&mut app, "simulate_model", args).unwrap();
        assert_eq!(run["until"]["at"], 4.0);
        set(&mut app, &Value::Null);
        assert!(app.document().stop_when.is_empty());
    }

    #[test]
    fn the_tree_tells_of_deadlocks_and_unbounded_places() {
        let mut app = made();
        let tree = call(&mut app, "reachability_tree", json!({})).unwrap();
        assert_eq!(tree["whole"], true);
        // The odd part is left: one end.
        let dead: Vec<_> = tree["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["dead"] == true)
            .collect();
        assert_eq!(dead.len(), tree["dead"].as_array().unwrap().len());
        assert!(
            dead.iter()
                .all(|n| n["marking"] == json!({ "p1": 1, "p2": 2 }))
        );
        assert_eq!(tree["places"]["p1"]["most_tokens"], 5);
        assert_eq!(tree["transitions"]["t1"]["fires"], true);
        assert_eq!(tree["nodes"][1]["by"], "t0");
        // Cut short, it says so.
        let args = json!({ "most": 3, "summary": true });
        let short = call(&mut app, "reachability_tree", args).unwrap();
        assert_eq!(short["whole"], false);
        assert!(short.get("nodes").is_none() && short["note"].is_string());
        // Arrivals without end.
        let ops = json!({ "operations": [{ "op": "add_arc", "from": "Make", "to": "Source" }] });
        call(&mut app, "edit_model", ops).unwrap();
        let tree = call(&mut app, "reachability_tree", json!({})).unwrap();
        assert_eq!(tree["places"]["p1"]["most_tokens"], "ω");
    }

    #[test]
    fn repeats_become_objects_in_one_step() {
        let mut app = App::default();
        app.load_new(shop(3));
        let before = meaning(&app.net);
        let items = json!(["Serve 2", "Free 2"]);
        let found = call(&mut app, "find_repeats", json!({ "items": items })).unwrap();
        assert_eq!(found["parts"].as_array().unwrap().len(), 3);
        assert_eq!(found["parts"][1]["sample"], true);
        assert_eq!(found["parameters"], json!(["Serve: delay", "Free: tokens"]));
        assert_eq!(found["sample_places_outside"], json!(["p1", "p2"]));
        assert!(app.net.objects.is_empty(), "nothing changed yet");

        let refuse = |app: &mut App, leave: Value| {
            call(
                app,
                "make_repeats",
                json!({ "items": items, "leave": leave }),
            )
            .unwrap_err()
        };
        assert!(refuse(&mut app, json!([2])).contains("itself"));
        assert!(refuse(&mut app, json!([4])).contains("there are 3"));
        assert!(app.net.objects.is_empty());

        let args = json!({
            "items": items, "name": "Cashier", "leave": [3],
            "expected_revision": found["revision"],
        });
        let made = call(&mut app, "make_repeats", args).unwrap();
        assert_eq!(made["template"], "Cashier");
        assert_eq!(made["objects"].as_array().unwrap().len(), 2);
        assert_eq!(meaning(&app.net), before);
        let renamed = made["renamed"].as_array().unwrap();
        assert_eq!(renamed.len(), 4, "{made}");
        let serve = renamed.iter().find(|r| r["was"] == "Serve 2").unwrap();
        assert_eq!(serve["name"], "Cashier 2.Serve");
        assert_eq!(app.net.transitions[2].name, "Serve");
        assert_eq!(serve["id"], "t2");
        let code = call(&mut app, "object_code", json!({ "object": "Cashier 1" })).unwrap();
        assert!(code["code"].as_str().unwrap().contains("fn "));
        call(&mut app, "undo_model", json!({})).unwrap();
        assert!(app.net.objects.is_empty());
        assert_eq!(meaning(&app.net), before);

        let queue = call(&mut app, "find_repeats", json!({ "items": ["Queue"] })).unwrap_err();
        assert!(queue.contains("transitions"), "{queue}");
    }

    #[test]
    fn scripts_may_call_them() {
        let mut app = made();
        let script = "tool(\"reachability_tree\", #{summary: true}).dead.len() + \
                      tool(\"find_repeats\", #{items: [\"Make\"]}).parts.len()";
        let result = call(&mut app, "run_script", json!({ "script": script })).unwrap();
        assert!(result["result"].as_i64().unwrap_or(0) >= 2, "{result}");
    }
}
