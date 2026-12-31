//! `run_series`: runs with several values of parameters, compared with their errors.

use super::fields::{names, number, text};
use super::{place_name, round, transition_name};
use crate::app::App;
use crate::diagram::place_id;
use crate::mcp::Output;
use crate::series_ui::{
    Failed, Goal, Kind, MOST_AXES, Of, Progress, Quantity, Results, Search, named, values,
};
use petri_core::Net;
use petri_sim::RunOutcome;
use serde_json::{Map, Value, json};
use std::sync::atomic::Ordering;

/// The most values of the parameters together.
const MOST_VALUES: usize = 100;

/// The values the parameter goes through.
fn sought(args: &Value) -> Result<Vec<f64>, String> {
    let list = match args.get("values") {
        Some(list) => (list.as_array())
            .and_then(|list| list.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>())
            .ok_or("`values` must be a list of numbers")?,
        None => {
            let field = |name| {
                number(args, name)?.ok_or_else(|| {
                    format!("give `values`, or `from`, `to` and `step`: `{name}` is missing")
                })
            };
            let (from, to, step) = (field("from")?, field("to")?, field("step")?);
            if step == 0.0 {
                return Err("`step` must not be 0".to_owned());
            }
            values(from, to, step, MOST_VALUES + 1)
        }
    };
    if list.is_empty() || list.len() > MOST_VALUES {
        return Err(format!("from 1 to {MOST_VALUES} values, please"));
    }
    Ok(list)
}

/// What the runs say of a quantity: the mean over them, its error and their deviation.
fn estimate(quantity: Quantity, runs: &[RunOutcome]) -> Value {
    let e = quantity.estimate(runs);
    match e.runs {
        0 => Value::Null,
        1 => json!(round(e.mean)),
        _ => json!({ "mean": round(e.mean), "error": round(e.error), "sd": round(e.deviation) }),
    }
}

/// These quantities of one thing, and of the tokens of each colour, where there are colours.
fn quantities(
    net: &Net,
    of: usize,
    told: &[(&str, Kind)],
    runs: &[RunOutcome],
) -> Map<String, Value> {
    let all = |colour: Option<usize>, one_copy: bool| -> Map<String, Value> {
        (told.iter())
            .map(|&(name, kind)| {
                let quantity = Quantity {
                    kind,
                    of,
                    colour,
                    one_copy,
                };
                (name, quantity)
            })
            .filter(|(_, quantity)| !one_copy || quantity.may_be_of_one_copy(net))
            .map(|(name, quantity)| (name.to_owned(), estimate(quantity, runs)))
            .filter(|(_, v)| !v.is_null())
            .collect()
    };
    let mut row = all(None, false);
    let one = all(None, true);
    if !one.is_empty() {
        row.insert("one_copy".into(), Value::Object(one));
    }
    if Quantity::new(told[0].1, of).may_be_of_a_colour(net) {
        let kinds = (0..=net.colours.len()).filter_map(|k| {
            let row = all(Some(k), false);
            let name = crate::mcp_tools::colours::kind_name(net, k).to_owned();
            (!row.is_empty()).then_some((name, Value::Object(row)))
        });
        row.insert("by_colour".into(), Value::Object(kinds.collect()));
    }
    row
}

/// What the runs with one value gave, by the names of the nodes; only of `items`, if any.
fn row(net: &Net, items: &[String], runs: &[RunOutcome]) -> Map<String, Value> {
    let wanted =
        |id: String, name: &str| items.is_empty() || items.iter().any(|i| *i == id || i == name);
    let mut row = Map::new();
    let place = [
        ("mean_tokens", Kind::MeanTokens),
        ("max_tokens", Kind::MostTokens),
        ("empty", Kind::Empty),
    ];
    let places = (0..net.places.len())
        .filter(|&i| net.places[i].reference.is_none())
        .filter(|&i| wanted(format!("p{i}"), &place_name(net, i)))
        .map(|i| {
            let mut of = quantities(net, i, &place, runs);
            of.insert("id".into(), json!(format!("p{i}")));
            of.insert("name".into(), json!(place_name(net, i)));
            Value::Object(of)
        });
    row.insert("places".into(), places.collect());
    let transition = [
        ("busy", Kind::Busy),
        ("firings", Kind::Ended),
        ("interrupted", Kind::Interrupted),
    ];
    let transitions = (0..net.transitions.len())
        .filter(|&i| wanted(format!("t{i}"), &transition_name(net, i)))
        .map(|i| {
            let mut of = quantities(net, i, &transition, runs);
            of.insert("id".into(), json!(format!("t{i}")));
            of.insert("name".into(), json!(transition_name(net, i)));
            Value::Object(of)
        });
    row.insert("transitions".into(), transitions.collect());
    if !net.token_times.is_empty() {
        let told = [
            ("mean", Kind::TokenTime),
            ("sd", Kind::TimeDeviation),
            ("least", Kind::ShortestTime),
            ("most", Kind::LongestTime),
        ];
        let times = net.token_times.iter().enumerate().map(|(i, time)| {
            let mut of = quantities(net, i, &told, runs);
            of.insert("name".into(), json!(net.token_time_name(time)));
            Value::Object(of)
        });
        row.insert("token_times".into(), times.collect());
    }
    row
}

/// The ids and names of `items` as they are in the net; references stand for their places.
fn items(net: &Net, args: &Value) -> Result<Vec<String>, String> {
    let mut found = match args.get("items") {
        Some(_) => names(args, "items")?,
        None => Vec::new(),
    };
    for item in &mut found {
        let place = (0..net.places.len())
            .find(|&i| *item == format!("p{i}") || *item == place_name(net, i));
        if let Some(i) = place {
            *item = format!("p{}", net.resolve(place_id(i)).0);
        } else if !(0..net.transitions.len())
            .any(|i| *item == format!("t{i}") || *item == transition_name(net, i))
        {
            return Err(format!("no place or transition `{item}`"));
        }
    }
    Ok(found)
}

/// The parameters and the values of each: `parameters`, or `parameter` alone.
fn axes(net: &Net, args: &Value) -> Result<(Vec<String>, Vec<Vec<f64>>), String> {
    let of = |args: &Value, name: &str| {
        if net.symbol(name).is_some() {
            return Ok((name.to_owned(), sought(args)?));
        }
        let known: Vec<&str> = net.symbols.iter().map(|s| s.name.as_str()).collect();
        Err(format!(
            "the model has no parameter `{name}`; it has: {}",
            known.join(", ")
        ))
    };
    let axes: Vec<(String, Vec<f64>)> = match args.get("parameters") {
        Some(list) => (list.as_array())
            .ok_or("`parameters` must be a list")?
            .iter()
            .map(|one| {
                of(
                    one,
                    text(one, "name").ok_or("a parameter needs its `name`")?,
                )
            })
            .collect::<Result<_, String>>()?,
        None => match text(args, "parameter") {
            Some(name) => vec![of(args, name)?],
            None => Vec::new(),
        },
    };
    let twice = |i: usize| axes[..i].iter().any(|(name, _)| *name == axes[i].0);
    if axes.len() > MOST_AXES || (0..axes.len()).any(twice) {
        return Err(format!("at most {MOST_AXES} different parameters, please"));
    }
    if (axes.iter().map(|(_, v)| v.len())).fold(1, usize::saturating_mul) > MOST_VALUES {
        return Err(format!(
            "at most {MOST_VALUES} choices of the values, please; `find` looks nearer by itself"
        ));
    }
    Ok(axes.into_iter().unzip())
}

/// The names of the quantities, as they are in the answer.
const QUANTITIES: [(&str, Kind); 10] = [
    ("mean_tokens", Kind::MeanTokens),
    ("max_tokens", Kind::MostTokens),
    ("empty", Kind::Empty),
    ("busy", Kind::Busy),
    ("firings", Kind::Ended),
    ("interrupted", Kind::Interrupted),
    ("time", Kind::TokenTime),
    ("time_sd", Kind::TimeDeviation),
    ("time_least", Kind::ShortestTime),
    ("time_most", Kind::LongestTime),
];

/// What to look for: `find`.
fn goal(net: &Net, find: &Value) -> Result<Goal, String> {
    let name = text(find, "quantity").ok_or("`find` needs a `quantity`")?;
    let Some((_, kind)) = QUANTITIES.iter().find(|(n, _)| *n == name) else {
        let all: Vec<&str> = QUANTITIES.iter().map(|(n, _)| *n).collect();
        return Err(format!("`quantity` is one of: {}", all.join(", ")));
    };
    let item = text(find, "of");
    let is = |id: String, name: &str| item.is_some_and(|i| *i == id || i == name);
    let of = match kind.of() {
        Of::Place => (0..net.places.len())
            .find(|&i| is(format!("p{i}"), &place_name(net, i)))
            .map(|i| net.resolve(place_id(i)).0 as usize),
        Of::Transition => {
            (0..net.transitions.len()).find(|&i| is(format!("t{i}"), &transition_name(net, i)))
        }
        Of::Way if item.is_none() && net.token_times.len() == 1 => Some(0),
        Of::Way => (net.token_times.iter()).position(|t| item == Some(&net.token_time_name(t))),
    }
    .ok_or("`of` of `find` must be a place, a transition or the name of a token time of the net")?;
    let colour = match text(find, "colour") {
        None => None,
        Some(name) => Some(
            (0..=net.colours.len())
                .find(|&k| crate::mcp_tools::colours::kind_name(net, k) == name)
                .ok_or_else(|| format!("no token colour `{name}`"))?,
        ),
    };
    let greatest = match text(find, "extreme") {
        Some("least") => false,
        Some("greatest") => true,
        _ => return Err("`extreme` of `find` is `least` or `greatest`".to_owned()),
    };
    let whole = |field: &str, usual: u32, least: u32, most: u32| {
        (find.get(field).and_then(Value::as_u64)).map_or(usual, |n| {
            u32::try_from(n).unwrap_or(most).clamp(least, most)
        })
    };
    let quantity = Quantity {
        kind: *kind,
        of,
        colour,
        one_copy: find.get("one_copy").and_then(Value::as_bool) == Some(true),
    };
    if quantity.one_copy && !quantity.may_be_of_one_copy(net) {
        return Err(
            "`one_copy` of `find` is for the tokens, firings and load of an object ×N, \
                    not for the most tokens of one colour"
                .to_owned(),
        );
    }
    Ok(Goal {
        quantity,
        greatest,
        rounds: whole("rounds", 2, 0, 100),
        runs: whole("runs", 40, 2, 100_000),
    })
}

/// The values of a point: the value of `parameter`, or all by their names.
fn at(args: &Value, names: &[String], at: &[f64]) -> Option<(String, Value)> {
    if names.is_empty() {
        None
    } else if args.get("parameters").is_none() {
        Some(("value".into(), json!(at[0])))
    } else {
        let all: Map<String, Value> = (names.iter().cloned())
            .zip(at.iter().map(|v| json!(v)))
            .collect();
        Some(("values".into(), Value::Object(all)))
    }
}

/// What was found and near which values, for the answer.
fn found(args: &Value, results: &Results) -> Option<Value> {
    let (goal, found) = (results.goal?, results.found?);
    let best = &results.points[found.best];
    let mut row: Map<String, Value> = at(args, &results.parameters, &best.at)
        .into_iter()
        .collect();
    row.insert("of".into(), estimate(goal.quantity, &best.runs));
    row.insert("runs".into(), json!(best.runs.len()));
    row.insert("last_steps".into(), json!(best.steps));
    row.insert("not_told_from_it".into(), json!(found.alike));
    row.insert("at_the_end_of_the_values".into(), json!(found.edge));
    Some(Value::Object(row))
}

impl App {
    pub(super) fn tool_series(&self, args: &Value) -> Result<Output, String> {
        const STEPS: u64 = 50_000_000;
        let time = number(args, "time")?.ok_or("`time` is required")?;
        if time <= 0.0 || !time.is_finite() {
            return Err("`time` must be above 0".to_owned());
        }
        let warmup = number(args, "warmup")?.unwrap_or(0.0).max(0.0);
        let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(1);
        let runs = (args.get("runs").and_then(Value::as_u64))
            .unwrap_or(10)
            .clamp(1, 100_000);
        let net = self.document();
        let items = items(&net, args)?;
        let (names, values) = axes(&net, args)?;
        let goal = match args.get("find") {
            Some(_) if names.is_empty() => {
                return Err("`find` needs `parameters` to change".to_owned());
            }
            Some(find) => Some(goal(&net, find)?),
            None => None,
        };
        let search = Search {
            net,
            names: names.clone(),
            values,
            goal,
            runs: u32::try_from(runs).unwrap_or(1),
            seed,
            end: time,
            warmup,
            most_steps: STEPS,
        };
        let flag = std::sync::Arc::clone(&self.given_up);
        let given_up = || flag.load(Ordering::Relaxed);
        let with = |at: &[f64]| {
            if at.is_empty() {
                String::new()
            } else {
                format!("with {}: ", named(&names, at))
            }
        };
        let results = (search.run(&self.registry, &Progress::default(), &given_up)).map_err(
            |failed| match failed {
                Failed::Stopped => "stopped: nobody waits for the result".to_owned(),
                Failed::Net(at, e) => format!("{}the net cannot run: {e}", with(&at)),
                Failed::Run(at, e) => format!("{}{e}", with(&at)),
                Failed::TooLong(at) => format!(
                    "{}stopped after 50 million steps: the net may fire endlessly at one moment, \
                     or `time` is too long",
                    with(&at)
                ),
            },
        )?;
        let rows: Vec<Value> = (results.points.iter())
            .map(|point| {
                let mut row = match goal {
                    // Of many points, only what is looked for, unless more is asked for.
                    Some(goal) if items.is_empty() => Map::from_iter([
                        ("of".to_owned(), estimate(goal.quantity, &point.runs)),
                        ("runs".to_owned(), json!(point.runs.len())),
                    ]),
                    _ => row(&results.net, &items, &point.runs),
                };
                row.extend(at(args, &names, &point.at));
                Value::Object(row)
            })
            .collect();
        let mut answer = json!({
            "time": time,
            "measured_from": warmup,
            "runs_of_each": runs,
            "seeds": format!("{seed}..{}", seed.wrapping_add(runs - 1)),
            "results": rows,
            "notes": "each is the mean over the runs; mean ± error covers the true mean with a probability of 95 %; sd: the deviation between the runs",
        });
        if let Some(found) = found(args, &results) {
            answer["found"] = found;
        }
        Ok(Output::Json(answer))
    }
}
