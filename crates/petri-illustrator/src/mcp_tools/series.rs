//! `run_series`: runs with several values of a parameter, compared with their errors.

use super::fields::{names, number, text};
use super::{place_name, round, transition_name};
use crate::app::App;
use crate::diagram::place_id;
use crate::mcp::Output;
use crate::series_ui::{Kind, Quantity, nets, threads, values};
use petri_core::Net;
use petri_sim::{RunOutcome, Series, SeriesError};
use serde_json::{Map, Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most values of the parameter.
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
    let all = |colour: Option<usize>| -> Map<String, Value> {
        let of = |&(name, kind): &(&str, Kind)| {
            (
                name.to_owned(),
                estimate(Quantity { kind, of, colour }, runs),
            )
        };
        told.iter().map(of).filter(|(_, v)| !v.is_null()).collect()
    };
    let mut row = all(None);
    if Quantity::new(told[0].1, of).may_be_of_a_colour(net) {
        let kinds = (0..=net.colours.len()).filter_map(|k| {
            let row = all(Some(k));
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
            .clamp(1, 1000);
        let net = self.document();
        let items = items(&net, args)?;
        let parameter = text(args, "parameter");
        let values = match parameter {
            Some(name) if net.symbol(name).is_none() => {
                let known: Vec<&str> = net.symbols.iter().map(|s| s.name.as_str()).collect();
                return Err(format!(
                    "the model has no parameter `{name}`; it has: {}",
                    known.join(", ")
                ));
            }
            Some(_) => sought(args)?,
            None => vec![0.0],
        };
        let with =
            |value: f64| parameter.map_or(String::new(), |p| format!("with {p} = {value}: "));
        let nets = nets(&net, parameter.unwrap_or(""), &values, &self.registry)
            .map_err(|(value, e)| format!("{}the net cannot run: {e}", with(value)))?;
        let series = Series {
            nets,
            runs: u32::try_from(runs).unwrap_or(1),
            seed,
            end: time,
            warmup,
            most_steps: STEPS,
        };
        let flag = std::sync::Arc::clone(&self.given_up);
        let given_up = || flag.load(Ordering::Relaxed);
        let outcomes = (series.run(&self.registry, threads(), &AtomicUsize::new(0), &given_up))
            .map_err(|e| match e {
                SeriesError::Stopped => "stopped: nobody waits for the result".to_owned(),
                SeriesError::Run(i, e) => format!("{}{e}", with(values[i])),
                SeriesError::TooLong(i) => format!(
                    "{}stopped after 50 million steps: the net may fire endlessly at one moment, \
                     or `time` is too long",
                    with(values[i])
                ),
            })?;
        let rows: Vec<Value> = (values.iter().zip(&outcomes))
            .map(|(value, runs)| {
                let mut row = row(&net, &items, runs);
                if parameter.is_some() {
                    row.insert("value".into(), json!(value));
                }
                Value::Object(row)
            })
            .collect();
        Ok(Output::Json(json!({
            "parameter": parameter,
            "time": time,
            "measured_from": warmup,
            "runs_of_each": runs,
            "seeds": format!("{seed}..{}", seed.wrapping_add(runs - 1)),
            "results": rows,
            "notes": "each is the mean over the runs; mean ± error covers the true mean with a probability of 95 %; sd: the deviation between the runs",
        })))
    }
}
