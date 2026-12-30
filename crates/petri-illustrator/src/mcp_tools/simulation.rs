//! `simulate_model`: runs and their statistics.

use super::colours;
use super::fields::number;
use super::{place_name, round, transition_name};
use crate::app::App;
use crate::diagram;
use crate::mcp::Output;
use serde_json::{Value, json};

impl App {
    pub(super) fn tool_simulate(&mut self, args: &Value) -> Result<Output, String> {
        const STEPS: u64 = 50_000_000;
        /// After so many steps it is asked whether the result is still wanted.
        const AT_ONCE: u64 = 100_000;
        let time = number(args, "time")?.ok_or("`time` is required")?;
        if time <= 0.0 || !time.is_finite() {
            return Err("`time` must be above 0".to_owned());
        }
        let warmup = number(args, "warmup")?.unwrap_or(0.0).max(0.0);
        let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(1);
        let runs = args
            .get("runs")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 100);
        let net = self.document();
        net.validate(&self.registry)
            .map_err(|e| format!("the net cannot run: {e}"))?;
        let until = crate::mcp_analysis::until(args, &net)?;
        let mut came_true = Vec::new();
        let mut place_means: Vec<Vec<f64>> = vec![Vec::new(); net.places.len()];
        let mut place_max = vec![0_u64; net.places.len()];
        let mut busy: Vec<Vec<f64>> = vec![Vec::new(); net.transitions.len()];
        let mut ends: Vec<Vec<f64>> = vec![Vec::new(); net.transitions.len()];
        let mut interrupted: Vec<Vec<f64>> = vec![Vec::new(); net.transitions.len()];
        let mut last = None;
        let mut kinds: Vec<Vec<petri_sim::KindStats>> = Vec::new();
        let mut stats_last = petri_sim::Statistics::default();
        let mut times = vec![petri_sim::Collected::default(); net.token_times.len()];
        for run in 0..runs {
            let mut sim = petri_sim::Simulation::new(&net, &self.registry, seed + run)
                .map_err(|e| e.to_string())?;
            sim.set_warmup(warmup);
            // One true from the start counts at once.
            let mut was_false = true;
            let mut reached = false;
            for _ in 0..STEPS / AT_ONCE {
                if self.given_up.load(std::sync::atomic::Ordering::Relaxed) {
                    return Err("stopped: nobody waits for the result".to_owned());
                }
                reached = match &until {
                    None => sim.run_until_bounded(time, &self.registry, AT_ONCE),
                    Some(until) => sim
                        .run_until_true(until, &mut was_false, time, &self.registry, AT_ONCE)
                        .map(|sought| {
                            if sought == petri_sim::Sought::Found {
                                came_true.push(sim.time());
                            }
                            sought != petri_sim::Sought::More
                        }),
                }
                .map_err(|e| e.to_string())?;
                if reached {
                    break;
                }
            }
            if !reached {
                return Err(format!(
                    "stopped at time {:.3} after 50 million steps: the net may fire endlessly \
                     at one moment (a transition with no delay that needs no tokens)",
                    sim.time()
                ));
            }
            for (all, own) in times.iter_mut().zip(sim.token_times()) {
                all.append(own);
            }
            let stats = sim.statistics();
            for (i, s) in stats.places.iter().enumerate() {
                place_means[i].push(s.mean);
                place_max[i] = place_max[i].max(s.max);
            }
            for (i, s) in stats.transitions.iter().enumerate() {
                busy[i].push(s.busy);
                #[allow(clippy::cast_precision_loss)]
                ends[i].push(s.ends as f64);
                #[allow(clippy::cast_precision_loss)]
                interrupted[i].push(s.interrupts as f64);
            }
            last = Some(sim.marking().clone());
            kinds.push(stats.kinds.clone());
            stats_last = stats;
        }
        let last = last.ok_or("there was no run")?;
        let summary = |values: &[f64]| -> Value {
            #[allow(clippy::cast_precision_loss)]
            let n = values.len() as f64;
            let mean = values.iter().sum::<f64>() / n;
            if values.len() > 1 {
                let sd =
                    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
                json!({ "mean": round(mean), "sd": round(sd) })
            } else {
                json!(round(mean))
            }
        };
        let one_copy = |total: f64, count: u32, range: petri_sim::Range| {
            json!({
                "mean": round(total / f64::from(count)),
                "least": round(range.least),
                "most": round(range.most),
            })
        };
        let places: Vec<Value> = net
            .places
            .iter()
            .enumerate()
            .filter(|(_, p)| p.reference.is_none())
            .map(|(i, _)| {
                let mut row = json!({
                    "id": format!("p{i}"),
                    "name": place_name(&net, i),
                    "mean_tokens": summary(&place_means[i]),
                    "max_tokens": place_max[i],
                    "tokens_at_end": last.get(diagram::place_id(i)),
                });
                if let Some(held) = colours::at_end(&net, &last, i) {
                    row["colours_at_end"] = held;
                    let held = (0..=net.colours.len()).filter_map(|kind| {
                        let of = || kinds.iter().map(|run| run[kind].places[i]);
                        let most = of().map(|s| s.max).max().filter(|&m| m > 0)?;
                        let means: Vec<f64> = of().map(|s| s.mean).collect();
                        let row = json!({ "mean_tokens": summary(&means), "max_tokens": most });
                        Some((colours::kind_name(&net, kind).to_owned(), row))
                    });
                    row["by_colour"] = Value::Object(held.collect());
                }
                let s = stats_last.places[i];
                if let Some(c) = s.copies {
                    row["copies"] = json!(c.count);
                    row["one_copy"] = json!({
                        "mean_tokens": one_copy(s.mean, c.count, c.mean),
                        "max_tokens": c.max,
                    });
                }
                row
            })
            .collect();
        let transitions: Vec<Value> = (0..net.transitions.len())
            .map(|i| {
                let mut row = json!({
                    "id": format!("t{i}"),
                    "name": transition_name(&net, i),
                    "busy": summary(&busy[i]),
                    "firings": summary(&ends[i]),
                });
                if interrupted[i].iter().any(|&n| n > 0.0) {
                    row["interrupted"] = summary(&interrupted[i]);
                }
                if (kinds.iter().flatten()).any(|kind| kind.transitions[i].is_some()) {
                    let of_kinds = (0..=net.colours.len()).filter_map(|kind| {
                        let of: Option<Vec<_>> =
                            kinds.iter().map(|run| run[kind].transitions[i]).collect();
                        let of = of?;
                        let busy: Vec<f64> = of.iter().map(|s| s.busy).collect();
                        #[allow(clippy::cast_precision_loss)]
                        let ends: Vec<f64> = of.iter().map(|s| s.ends as f64).collect();
                        let row = json!({ "busy": summary(&busy), "firings": summary(&ends) });
                        Some((colours::kind_name(&net, kind).to_owned(), row))
                    });
                    row["by_colour"] = Value::Object(of_kinds.collect());
                }
                let s = stats_last.transitions[i];
                if let Some(c) = s.copies {
                    row["copies"] = json!(c.count);
                    #[allow(clippy::cast_precision_loss)]
                    let ends = s.ends as f64;
                    row["one_copy"] = json!({
                        "busy": one_copy(s.busy, c.count, c.busy),
                        "firings": one_copy(ends, c.count, c.ends),
                    });
                }
                row
            })
            .collect();
        let mut result = json!({
            "time": time,
            "measured_from": warmup,
            "runs": runs,
            "seeds": format!("{seed}..{}", seed + runs - 1),
            "places": places,
            "transitions": transitions,
            "notes": "mean_tokens is time-weighted; busy is the mean number of firings in progress (for one channel, the share of time firing); firings counts firings that ended in the measured time",
        });
        if !times.is_empty() {
            result["token_times"] = super::token_times::results(&net, &times);
        }
        if until.is_some() {
            result["until"] = json!({ "came_true_in_runs": came_true.len() });
            if !came_true.is_empty() {
                result["until"]["at"] = summary(&came_true);
            }
        }
        Ok(Output::Json(result))
    }
}
