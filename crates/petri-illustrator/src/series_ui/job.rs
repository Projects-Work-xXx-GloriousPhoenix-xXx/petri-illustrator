//! The runs of a series, on threads of their own while the window goes on being drawn.

use crate::i18n::trf;
use petri_core::{ArcKindRegistry, Net};
use petri_sim::{RunOutcome, Series, SeriesError};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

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
    (0..=steps.min(most - 1))
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let value = from + k as f64 * step;
            // 0.3 and not 0.30000000000000004.
            format!("{value:.10}").parse().unwrap_or(value)
        })
        .collect()
}

/// The nets for the `values` of `parameter`; or what is wrong with one.
pub(crate) fn nets(
    net: &Net,
    parameter: &str,
    values: &[f64],
    registry: &ArcKindRegistry,
) -> Result<Vec<Net>, (f64, petri_core::Error)> {
    (values.iter())
        .map(|&value| {
            let mut net = net.clone();
            for symbol in net.symbols.iter_mut().filter(|s| s.name == parameter) {
                symbol.value = value;
            }
            // With its instances, whose templates are bound to it.
            crate::templates::derive_all(&mut net);
            net.apply_symbols().map_err(|e| (value, e))?;
            net.validate(registry).map_err(|e| (value, e))?;
            Ok(net)
        })
        .collect()
}

/// How many threads to run on: all but one, which is left for the window.
pub(crate) fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).max(1))
}

type Outcome = Result<Vec<Vec<RunOutcome>>, SeriesError>;

/// A series that is running. Dropped, it stops.
#[derive(Debug)]
pub(super) struct Job {
    stop: Arc<AtomicBool>,
    done: Arc<AtomicUsize>,
    all: usize,
    outcome: mpsc::Receiver<Outcome>,
}

impl Job {
    pub(super) fn start(series: Series) -> Self {
        let (stop, done) = (Arc::new(AtomicBool::new(false)), Arc::default());
        let (give, outcome) = mpsc::channel();
        let job = Self {
            stop: Arc::clone(&stop),
            done: Arc::clone(&done),
            all: series.nets.len() * series.runs as usize,
            outcome,
        };
        std::thread::spawn(move || {
            let registry = ArcKindRegistry::with_builtins();
            let stopped = || stop.load(Ordering::Relaxed);
            let _ = give.send(series.run(&registry, threads(), &done, &stopped));
        });
        job
    }

    /// The part of the runs that are over.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn part(&self) -> f32 {
        self.done.load(Ordering::Relaxed) as f32 / self.all.max(1) as f32
    }

    pub(super) fn outcome(&self) -> Option<Outcome> {
        match self.outcome.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(SeriesError::Stopped)),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What went wrong with the runs of `parameter = value`.
pub(super) fn problem(parameter: Option<&str>, value: f64, e: &impl std::fmt::Display) -> String {
    let reason = crate::i18n::problem(e);
    match parameter {
        Some(name) => trf!("With {name} = {value}: {reason}", name, value, reason),
        None => reason,
    }
}
