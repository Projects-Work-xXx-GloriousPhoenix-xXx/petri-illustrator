//! The times of tokens between places: setting them, and what a run says of them.

use super::batch::Batch;
use super::{place_name, round};
use crate::diagram::place_id;
use petri_core::{Net, PlaceId, TokenTime};
use petri_sim::{Collected, Law};
use serde_json::{Value, json};

/// `set_token_times`: what a run measures from now on.
pub(super) fn set(net: &mut Net, batch: &Batch, op: &Value) -> Result<(), String> {
    let list = (op.get("times").and_then(Value::as_array))
        .ok_or("`times` is required: a list of {from, to} ([]: none)")?;
    let mut times = Vec::new();
    for entry in list {
        let place = |name: &str| -> Result<PlaceId, String> {
            let given = (entry.get(name).and_then(Value::as_str))
                .ok_or_else(|| format!("a time needs `{name}`, a place"))?;
            Ok(net.resolve(place_id(batch.place(net, given)?)))
        };
        let mut time = TokenTime::new(place("from")?, place("to")?);
        if let Some(name) = entry.get("name").and_then(Value::as_str) {
            name.clone_into(&mut time.name);
        }
        for (name, carries) in entry
            .get("carries")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let carries = (carries.as_bool()).ok_or("`carries` is {place: true or false}")?;
            time.carries
                .push((place_id(batch.place(net, name)?), carries));
        }
        times.push(time);
    }
    net.token_times = times;
    Ok(())
}

/// The times of the net, with the places on the way of each.
pub(super) fn describe(net: &Net) -> Value {
    let of = |time: &TokenTime| {
        let way: serde_json::Map<String, Value> = (net.way(time).iter())
            .map(|on| (format!("p{}", on.place.0), json!(on.carries)))
            .collect();
        json!({
            "name": net.token_time_name(time),
            "from": format!("p{}", net.resolve(time.from).0),
            "to": format!("p{}", net.resolve(time.to).0),
            "possible": net.leads(time),
            "carries": way,
        })
    };
    net.token_times.iter().map(of).collect()
}

/// A law, written as that of a delay is.
fn law(law: &Law) -> Value {
    match law {
        Law::Delay(law) => json!(law),
        Law::Gamma { mean, shape } => {
            json!({ "law": "gamma", "mean": round(*mean), "shape": round(*shape) })
        }
        Law::Lognormal { mean, deviation } => json!({
            "law": "lognormal", "log_mean": round(*mean), "log_deviation": round(*deviation),
        }),
        Law::Weibull { scale, shape } => {
            json!({ "law": "weibull", "scale": round(*scale), "shape": round(*shape) })
        }
    }
}

/// What runs measured of each time, all together, with the laws that fit.
pub(super) fn results(net: &Net, collected: &[Collected]) -> Value {
    let of = |(time, times): (&TokenTime, &Collected)| {
        let s = times.summary();
        let mut row = json!({
            "name": net.token_time_name(time),
            "from": place_name(net, net.resolve(time.from).0 as usize),
            "to": place_name(net, net.resolve(time.to).0 as usize),
            "tokens": s.count,
        });
        if s.count > 0 {
            row["mean"] = json!(round(s.mean));
            row["sd"] = json!(round(s.deviation));
            row["least"] = json!(round(s.least));
            row["most"] = json!(round(s.most));
        }
        let laws: Vec<Value> = (petri_sim::fit(times.values()).iter())
            .map(|f| {
                json!({
                    "law": law(&f.law),
                    "chi_squared": round(f.chi_squared),
                    "degrees_of_freedom": f.degrees,
                    "probability": round(f.probability),
                    "distance": round(f.distance),
                    "fits": f.fits(),
                })
            })
            .collect();
        if !laws.is_empty() {
            row["laws"] = json!(laws);
        }
        row
    };
    net.token_times.iter().zip(collected).map(of).collect()
}
