//! The runs of a series: over a grid of values of parameters, and then nearer and nearer to where
//! a quantity is the least or the greatest, with finer steps and more runs.

use super::results::Results;
use super::{Quantity, threads};
use petri_core::{ArcKindRegistry, Net};
use petri_sim::{Collected, Estimate, RunOutcome, Series, SeriesError, SimError};
use std::cmp::Ordering as Order;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most parameters that change at once.
pub(crate) const MOST_AXES: usize = 3;
/// The most points of the grid.
pub(crate) const MOST_POINTS: usize = 1000;
/// Near how many different points one looks at once.
const MOST_CENTRES: usize = 3;

/// A parameter of the model and the values it goes through.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Axis {
    pub(crate) name: String,
    pub(crate) from: f64,
    pub(crate) to: f64,
    pub(crate) step: f64,
}

impl Axis {
    /// From the value of the parameter now to twice that.
    pub(crate) fn of(net: &Net, name: &str) -> Self {
        let value = net.symbol(name).map_or(0.0, |s| s.value);
        let size = if value == 0.0 { 1.0 } else { value };
        let mut step = size / 5.0;
        // Of whole numbers, such as machines, whole steps.
        if value.fract() == 0.0 && value != 0.0 {
            step = step.abs().ceil();
        }
        Self {
            name: name.to_owned(),
            from: value,
            to: value + size,
            step,
        }
    }

    pub(crate) fn values(&self) -> Vec<f64> {
        values(self.from, self.to, self.step, MOST_POINTS + 1)
    }
}

/// 0.3 and not 0.30000000000000004.
fn plain(value: f64) -> f64 {
    format!("{value:.10}").parse().unwrap_or(value)
}

/// Half of `step`, while [`plain`] still tells the points apart.
fn finer(step: f64, whole: bool) -> f64 {
    if whole {
        (step / 2.0).ceil()
    } else if step > 1e-8 {
        step / 2.0
    } else {
        step
    }
}

/// The values from `from` to `to` by `step`, at most `most` of them.
pub(crate) fn values(from: f64, to: f64, step: f64, most: usize) -> Vec<f64> {
    if !(from.is_finite() && to.is_finite() && step.is_finite()) || step == 0.0 || from == to {
        return vec![from];
    }
    let step = step.abs() * (to - from).signum();
    // The last one counts though the steps do not add up to it exactly.
    let steps = ((to - from) / step + 1e-9).floor();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = steps as usize;
    #[allow(clippy::cast_precision_loss)]
    let value = |k: usize| plain(from + k as f64 * step);
    (0..=steps.min(most - 1)).map(value).collect()
}

/// Every choice of one value of each; without any, the one choice of nothing.
pub(crate) fn grid(values: &[Vec<f64>]) -> Vec<Vec<f64>> {
    values.iter().fold(vec![Vec::new()], |all, values| {
        (all.iter())
            .flat_map(|at| values.iter().map(|v| [&at[..], &[*v]].concat()))
            .collect()
    })
}

/// The nets with the parameters `names` at each of `points`; or which is wrong, and how.
pub(crate) fn nets(
    net: &Net,
    names: &[String],
    points: &[Vec<f64>],
    registry: &ArcKindRegistry,
) -> Result<Vec<Net>, (usize, petri_core::Error)> {
    (points.iter().enumerate())
        .map(|(i, at)| {
            let mut net = net.clone();
            for (name, value) in names.iter().zip(at) {
                for symbol in net.symbols.iter_mut().filter(|s| s.name == *name) {
                    symbol.value = *value;
                }
            }
            // With its instances, whose templates are bound to them.
            crate::templates::derive_all(&mut net);
            net.apply_symbols().map_err(|e| (i, e))?;
            net.validate(registry).map_err(|e| (i, e))?;
            Ok(net)
        })
        .collect()
}

/// What is looked for.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Goal {
    pub(crate) quantity: Quantity,
    pub(crate) greatest: bool,
    /// How many times one looks nearer, each time with steps half as long.
    pub(crate) rounds: u32,
    /// How many runs of each point there.
    pub(crate) runs: u32,
}

impl Goal {
    fn mean(&self, point: &Point) -> f64 {
        self.quantity.estimate(&point.runs).mean
    }

    /// Whether `a` is before `b`: better, by the means. Where there is nothing to tell is last.
    fn order(&self, a: &Point, b: &Point) -> Order {
        let told = |p: &Point| self.quantity.estimate(&p.runs).runs > 0;
        let (x, y) = (self.mean(a), self.mean(b));
        let better = if self.greatest {
            y.total_cmp(&x)
        } else {
            x.total_cmp(&y)
        };
        told(b).cmp(&told(a)).then(better)
    }

    /// Whether the runs do not tell `point` from `best`. Runs of one seed are compared with one
    /// another: what chance did to both does not count.
    fn alike(&self, best: &Point, point: &Point) -> bool {
        let of = Estimate::of(
            (best.runs.iter().zip(&point.runs))
                .map(|(a, b)| self.quantity.of_run(a) - self.quantity.of_run(b)),
        );
        of.runs > 1 && of.mean.abs() <= of.error
    }

    /// The best of `points`, and others, not next to it, that may be as good.
    fn centres<'a>(&self, points: &[&'a Point]) -> Vec<&'a Point> {
        let mut order = points.to_vec();
        order.sort_by(|a, b| self.order(a, b));
        let mut centres: Vec<&Point> = Vec::new();
        for point in order {
            let next_to = |c: &&Point| {
                (c.at.iter().zip(&point.at).zip(&point.steps))
                    .all(|((a, b), step)| (a - b).abs() <= 1.5 * step)
            };
            if centres.first().is_none_or(|best| self.alike(best, point))
                && !centres.iter().any(next_to)
            {
                centres.push(point);
            }
            if centres.len() == MOST_CENTRES {
                break;
            }
        }
        centres
    }
}

/// The runs with one choice of the values.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Point {
    pub(crate) at: Vec<f64>,
    /// How far the next ones were, along each parameter.
    pub(crate) steps: Vec<f64>,
    /// The steps of all the looks it was run in, from the grid on.
    pub(crate) areas: Vec<Vec<f64>>,
    /// 0 for the grid, then in which look nearer it was run.
    pub(crate) round: u32,
    /// How many runs there were.
    pub(crate) count: usize,
    /// What they gave, until that is put together.
    #[serde(skip)]
    pub(crate) runs: Vec<RunOutcome>,
    /// The times of tokens of all the runs together: of all tokens, then of each kind.
    #[serde(skip)]
    pub(crate) collected: Vec<Vec<Collected>>,
}

/// The best point found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Found {
    /// Its number among the points.
    pub(crate) best: usize,
    /// How many others of the last look the runs do not tell from it.
    pub(crate) alike: usize,
    /// Whether it is at an end of the values of some parameter: beyond it may be better ones.
    pub(crate) edge: bool,
}

/// Why there are no results.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Failed {
    Stopped,
    /// The net does not allow these values.
    Net(Vec<f64>, petri_core::Error),
    Run(Vec<f64>, SimError),
    TooLong(Vec<f64>),
}

/// How far the work is: the runs that are over, of how many now, and the look nearer.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub(crate) done: AtomicUsize,
    pub(crate) all: AtomicUsize,
    pub(crate) round: AtomicUsize,
}

/// All that is to be run.
#[derive(Debug, Clone)]
pub(crate) struct Search {
    pub(crate) net: Net,
    pub(crate) names: Vec<String>,
    /// The values of each.
    pub(crate) values: Vec<Vec<f64>>,
    pub(crate) goal: Option<Goal>,
    pub(crate) runs: u32,
    pub(crate) seed: u64,
    pub(crate) end: f64,
    pub(crate) warmup: f64,
    pub(crate) most_steps: u64,
}

impl Search {
    /// Whether the net allows the values of the grid.
    pub(crate) fn check(&self, registry: &ArcKindRegistry) -> Result<(), Failed> {
        let points = grid(&self.values);
        nets(&self.net, &self.names, &points, registry)
            .map(|_| ())
            .map_err(|(i, e)| Failed::Net(points[i].clone(), e))
    }

    pub(crate) fn run(
        self,
        registry: &ArcKindRegistry,
        progress: &Progress,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Results, Failed> {
        let steps: Vec<f64> = self.values.iter().map(|v| least_step(v)).collect();
        let first = (grid(&self.values).into_iter())
            .map(|at| (at, steps.clone()))
            .collect();
        let mut points = self.points(first, 0, self.runs, registry, progress, stopped)?;
        if let Some(goal) = self.goal.filter(|_| !self.names.is_empty()) {
            let whole: Vec<bool> = (0..self.names.len())
                .map(|i| self.is_whole(i, registry))
                .collect();
            for round in 1..=goal.rounds {
                let last: Vec<&Point> = points.iter().filter(|p| p.round == round - 1).collect();
                let centres = goal.centres(&last);
                // Whole values next to one another, or as near as numbers can be told apart: once
                // is enough, for more runs of them.
                let finest = |c: &&Point| {
                    (c.steps.iter().zip(&whole)).all(|(s, whole)| finer(*s, *whole) == *s)
                };
                if round > 1 && centres.iter().all(finest) {
                    break;
                }
                let next = self.nearer(&centres, &whole);
                let mut next = self.points(next, round, goal.runs, registry, progress, stopped)?;
                for point in &mut next {
                    if let Some(old) = points.iter().find(|p| p.at == point.at) {
                        point.areas = [&old.areas[..], &point.areas[..]].concat();
                    }
                }
                points.retain(|p| next.iter().all(|n| n.at != p.at));
                points.extend(next);
            }
        }
        points.sort_by(|a, b| {
            let order = |(a, b): (&f64, &f64)| a.total_cmp(b);
            (a.at.iter().zip(&b.at).map(order))
                .find(|o| o.is_ne())
                .unwrap_or(Order::Equal)
        });
        let found = self.found(&points);
        Ok(Results::new(self.net, self.names, points, self.goal, found))
    }

    /// The runs of the points `at`, each with the steps to its neighbours.
    fn points(
        &self,
        at: Vec<(Vec<f64>, Vec<f64>)>,
        round: u32,
        runs: u32,
        registry: &ArcKindRegistry,
        progress: &Progress,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Vec<Point>, Failed> {
        let places: Vec<Vec<f64>> = at.iter().map(|(at, _)| at.clone()).collect();
        let nets = nets(&self.net, &self.names, &places, registry)
            .map_err(|(i, e)| Failed::Net(places[i].clone(), e))?;
        progress.done.store(0, Ordering::Relaxed);
        progress
            .all
            .store(nets.len() * runs as usize, Ordering::Relaxed);
        progress.round.store(round as usize, Ordering::Relaxed);
        let series = Series {
            nets,
            runs,
            seed: self.seed,
            end: self.end,
            warmup: self.warmup,
            most_steps: self.most_steps,
        };
        let outcomes = series
            .run(registry, threads(), &progress.done, stopped)
            .map_err(|e| failed(e, &places))?;
        Ok((at.into_iter().zip(outcomes))
            .map(|((at, steps), runs)| Point {
                at,
                areas: vec![steps.clone()],
                steps,
                round,
                count: runs.len(),
                runs,
                collected: Vec::new(),
            })
            .collect())
    }

    /// The points around `centres`, no farther than their neighbours, by half the step.
    fn nearer(&self, centres: &[&Point], whole: &[bool]) -> Vec<(Vec<f64>, Vec<f64>)> {
        let mut found: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
        for centre in centres {
            let steps: Vec<f64> = (centre.steps.iter().zip(whole))
                .map(|(step, whole)| finer(*step, *whole))
                .collect();
            let along: Vec<Vec<f64>> = (0..steps.len())
                .map(|i| {
                    let (at, step) = (centre.at[i], steps[i]);
                    if step == 0.0 {
                        return vec![at];
                    }
                    let ends =
                        |f: fn(f64, f64) -> f64, from| self.values[i].iter().copied().fold(from, f);
                    let (least, most) = (
                        ends(f64::min, f64::INFINITY),
                        ends(f64::max, f64::NEG_INFINITY),
                    );
                    (-2..=2)
                        .map(|k| f64::from(k) * step)
                        .filter(|by| by.abs() <= centre.steps[i] * (1.0 + 1e-9))
                        .map(|by| plain(at + by))
                        .filter(|v| (least..=most).contains(v))
                        .collect()
                })
                .collect();
            for at in grid(&along) {
                if found.iter().all(|(known, _)| *known != at) {
                    found.push((at, steps.clone()));
                }
            }
        }
        found
    }

    /// Whether parameter `i` counts something, so that the net takes only whole values of it.
    fn is_whole(&self, i: usize, registry: &ArcKindRegistry) -> bool {
        let Some(at) = grid(&self.values).into_iter().next() else {
            return false;
        };
        at[i].fract() == 0.0
            && [-0.5, 0.5].iter().all(|by| {
                let mut at = at.clone();
                at[i] += by;
                nets(&self.net, &self.names, &[at], registry).is_err()
            })
    }

    fn found(&self, points: &[Point]) -> Option<Found> {
        let goal = self.goal?;
        let last = points.iter().map(|p| p.round).max()?;
        let near = || points.iter().enumerate().filter(|(_, p)| p.round == last);
        let (best, point) = near().min_by(|(_, a), (_, b)| goal.order(a, b))?;
        if goal.quantity.estimate(&point.runs).runs == 0 {
            return None;
        }
        #[allow(clippy::float_cmp)] // the very values given
        let edge = (self.values.iter().zip(&point.at)).any(|(all, at)| {
            all.len() > 1 && (all.iter().all(|v| v >= at) || all.iter().all(|v| v <= at))
        });
        Some(Found {
            best,
            alike: near()
                .filter(|(i, p)| *i != best && goal.alike(point, p))
                .count(),
            edge,
        })
    }
}

pub(super) fn failed(e: SeriesError, points: &[Vec<f64>]) -> Failed {
    match e {
        SeriesError::Stopped => Failed::Stopped,
        SeriesError::Run(i, e) => Failed::Run(points[i].clone(), e),
        SeriesError::TooLong(i) => Failed::TooLong(points[i].clone()),
    }
}

/// How far the nearest two of `values` are from one another; 0 for a single one.
fn least_step(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let least = (sorted.windows(2))
        .map(|w| plain(w[1] - w[0]))
        .filter(|d| *d > 0.0)
        .fold(f64::INFINITY, f64::min);
    if least.is_finite() { least } else { 0.0 }
}
