//! A series of runs: nets that differ in the value of a parameter, each run with several seeds.

use crate::{Collected, SimError, Simulation, Statistics, Summary};
use petri_core::{ArcKindRegistry, Net};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// What to run.
#[derive(Debug, Clone)]
pub struct Series {
    /// A net for each value of the parameter.
    pub nets: Vec<Net>,
    /// How many times each is run: with the seeds from `seed` on, the same for every net, so that
    /// chance disturbs a comparison of them less.
    pub runs: u32,
    pub seed: u64,
    pub end: f64,
    /// Statistics are kept from this time on.
    pub warmup: f64,
    /// The most steps of one run.
    pub most_steps: u64,
}

/// What one run of a series gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunOutcome {
    pub statistics: Statistics,
    /// For each of [`Net::token_times`].
    pub times: Vec<Summary>,
    /// The same for each kind of tokens: plain, then each colour; empty in a net without them.
    pub times_by_kind: Vec<Vec<Summary>>,
    /// The times themselves, a sample if there are many: of all tokens, then of each kind.
    pub collected: Vec<Vec<Collected>>,
}

/// Why a series was not finished.
#[derive(Debug, Clone, PartialEq)]
pub enum SeriesError {
    /// The caller stopped it.
    Stopped,
    /// A run of the net of this number cannot go on.
    Run(usize, SimError),
    /// A run of the net of this number takes more than [`Series::most_steps`].
    TooLong(usize),
}

impl Series {
    /// Runs it all on `threads` threads; what it gives does not depend on their number. `done` is
    /// how many runs are over; it asks `stopped` from time to time whether to give up. Returns
    /// the runs of each net.
    ///
    /// # Errors
    /// See [`SeriesError`].
    pub fn run(
        &self,
        registry: &ArcKindRegistry,
        threads: usize,
        done: &AtomicUsize,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Vec<Vec<RunOutcome>>, SeriesError> {
        self.spread(threads, done, stopped, &|net, run, give_up| {
            self.one(net, run, registry, give_up)
        })
    }

    /// Runs it all without a warm-up and follows it from 0 to the end in `parts` equal parts:
    /// after each, `tell` says what there is of the run up to then. Returns that of each part of
    /// each run of each net; the outcomes have no times themselves, only what they come to.
    ///
    /// # Errors
    /// See [`SeriesError`].
    pub fn follow<T: Send>(
        &self,
        parts: u32,
        registry: &ArcKindRegistry,
        threads: usize,
        done: &AtomicUsize,
        stopped: &(dyn Fn() -> bool + Sync),
        tell: &(dyn Fn(&RunOutcome) -> T + Sync),
    ) -> Result<Vec<Vec<Vec<T>>>, SeriesError> {
        self.spread(threads, done, stopped, &|net, run, give_up| {
            let mut sim = self.start(net, run, registry)?;
            let mut left = self.most_steps;
            (1..=parts)
                .map(|part| {
                    let end = self.end * f64::from(part) / f64::from(parts);
                    self.go_on(&mut sim, net, end, registry, give_up, &mut left)?;
                    Ok(tell(&outcome(&sim, Vec::new())))
                })
                .collect()
        })
    }

    /// Does `one` for every run of every net.
    fn spread<T: Send>(
        &self,
        threads: usize,
        done: &AtomicUsize,
        stopped: &(dyn Fn() -> bool + Sync),
        one: &OneRun<'_, T>,
    ) -> Result<Vec<Vec<T>>, SeriesError> {
        let runs = self.runs as usize;
        let all = self.nets.len() * runs;
        let next = AtomicUsize::new(0);
        let failed = AtomicBool::new(false);
        let outcomes: Mutex<Vec<Option<T>>> = Mutex::new((0..all).map(|_| None).collect());
        let error: Mutex<Option<(usize, SeriesError)>> = Mutex::new(None);
        let give_up = || failed.load(Ordering::Relaxed) || stopped();
        let work = || {
            loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                if k >= all || give_up() {
                    return;
                }
                let (net, run) = (k / runs, k % runs);
                match one(net, run as u64, &give_up) {
                    Ok(outcome) => {
                        if let Ok(mut outcomes) = outcomes.lock() {
                            outcomes[k] = Some(outcome);
                        }
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(e) => {
                        failed.store(true, Ordering::Relaxed);
                        // Of several, the first in order that is not only a stop for another.
                        if let Ok(mut error) = error.lock()
                            && e != SeriesError::Stopped
                            && error.as_ref().is_none_or(|(at, _)| k < *at)
                        {
                            *error = Some((k, e));
                        }
                        return;
                    }
                }
            }
        };
        std::thread::scope(|scope| {
            for _ in 0..threads.clamp(1, all.max(1)) {
                scope.spawn(work);
            }
        });
        if let Some((_, error)) = error.into_inner().ok().flatten() {
            return Err(error);
        }
        let outcomes: Option<Vec<T>> =
            (outcomes.into_inner().ok()).and_then(|o| o.into_iter().collect());
        let mut outcomes = outcomes.ok_or(SeriesError::Stopped)?.into_iter();
        Ok((self.nets.iter())
            .map(|_| outcomes.by_ref().take(runs).collect())
            .collect())
    }

    /// How many values of each time a run keeps, so that all of them fit into memory.
    fn kept_by_a_run(&self, net: usize) -> usize {
        const ALL: usize = 4_000_000;
        let net = &self.nets[net];
        let kinds = if net.has_coloured_tokens() {
            net.colours.len() + 2
        } else {
            1
        };
        let lists = self.nets.len() * self.runs as usize * kinds * net.token_times.len();
        (ALL / lists.max(1)).clamp(1, 100_000)
    }

    /// About how much memory the outcome of one run of `net` takes, with few of the times.
    #[must_use]
    pub fn bytes_of_a_run(net: &Net) -> usize {
        let kinds = if net.has_coloured_tokens() {
            net.colours.len() + 2
        } else {
            1
        };
        let nodes = net.places.len() * size_of::<crate::PlaceStats>()
            + net.transitions.len() * size_of::<Option<crate::TransitionStats>>();
        let times = net.token_times.len() * (size_of::<Collected>() + size_of::<Summary>() + 16);
        size_of::<RunOutcome>() + kinds * (nodes + times)
    }

    fn start(
        &self,
        net: usize,
        run: u64,
        registry: &ArcKindRegistry,
    ) -> Result<Simulation, SeriesError> {
        let seed = self.seed.wrapping_add(run);
        Simulation::new(&self.nets[net], registry, seed).map_err(|e| SeriesError::Run(net, e))
    }

    /// Runs `sim`, of net number `net`, to `end`, with the steps `left`.
    fn go_on(
        &self,
        sim: &mut Simulation,
        net: usize,
        end: f64,
        registry: &ArcKindRegistry,
        give_up: &dyn Fn() -> bool,
        left: &mut u64,
    ) -> Result<(), SeriesError> {
        const AT_ONCE: u64 = 20_000;
        let failed = |e| SeriesError::Run(net, e);
        while !(sim.run_until_bounded(end, registry, AT_ONCE.min(*left))).map_err(failed)? {
            *left = left.saturating_sub(AT_ONCE);
            if *left == 0 {
                return Err(SeriesError::TooLong(net));
            }
            if give_up() {
                return Err(SeriesError::Stopped);
            }
        }
        Ok(())
    }

    fn one(
        &self,
        net: usize,
        run: u64,
        registry: &ArcKindRegistry,
        give_up: &dyn Fn() -> bool,
    ) -> Result<RunOutcome, SeriesError> {
        let mut sim = self.start(net, run, registry)?;
        sim.set_warmup(self.warmup);
        let mut left = self.most_steps;
        self.go_on(&mut sim, net, self.end, registry, give_up, &mut left)?;
        let most = self.kept_by_a_run(net);
        let thinned = |times: Vec<&Collected>| {
            let thin = |t: &Collected| {
                let mut t = t.clone();
                t.thin(most);
                t
            };
            times.into_iter().map(thin).collect()
        };
        let collected = std::iter::once(sim.token_times())
            .chain(sim.token_times_by_kind())
            .map(thinned)
            .collect();
        Ok(outcome(&sim, collected))
    }
}

/// Does one run of a net, by its number and that of the run, and may ask whether to give up.
type OneRun<'a, T> = dyn Fn(usize, u64, &dyn Fn() -> bool) -> Result<T, SeriesError> + Sync + 'a;

fn outcome(sim: &Simulation, collected: Vec<Vec<Collected>>) -> RunOutcome {
    RunOutcome {
        collected,
        statistics: sim.statistics(),
        times: sim.token_times().iter().map(|t| t.summary()).collect(),
        times_by_kind: (sim.token_times_by_kind().iter())
            .map(|times| times.iter().map(|t| t.summary()).collect())
            .collect(),
    }
}

/// What independent runs say of a value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Estimate {
    pub runs: usize,
    pub mean: f64,
    /// The standard deviation between the runs; 0 for fewer than two.
    pub deviation: f64,
    /// Half the width of the interval that covers the true mean with a probability of 95 %, by
    /// Student's distribution; 0 for fewer than two runs.
    pub error: f64,
}

impl Estimate {
    /// Of the values of the runs; those that are not numbers are left out.
    #[must_use]
    pub fn of(values: impl IntoIterator<Item = f64>) -> Self {
        let values: Vec<f64> = values.into_iter().filter(|v| v.is_finite()).collect();
        let runs = values.len();
        if runs == 0 {
            return Self::default();
        }
        #[allow(clippy::cast_precision_loss)]
        let n = runs as f64;
        let mean = values.iter().sum::<f64>() / n;
        let deviation = if runs > 1 {
            (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt()
        } else {
            0.0
        };
        let error = if runs > 1 {
            student(runs - 1) * deviation / n.sqrt()
        } else {
            0.0
        };
        Self {
            runs,
            mean,
            deviation,
            error,
        }
    }
}

/// The value that Student's distribution with these degrees of freedom exceeds in size with a
/// probability of 5 %.
fn student(degrees: usize) -> f64 {
    const FIRST: [f64; 10] = [
        12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228,
    ];
    if let Some(value) = degrees.checked_sub(1).and_then(|i| FIRST.get(i)) {
        return *value;
    }
    // The expansion by the powers of 1/n around the normal distribution.
    let z = 1.959_964_f64;
    #[allow(clippy::cast_precision_loss)]
    let n = degrees as f64;
    z + (z.powi(3) + z) / (4.0 * n)
        + (5.0 * z.powi(5) + 16.0 * z.powi(3) + 3.0 * z) / (96.0 * n * n)
        + (3.0 * z.powi(7) + 19.0 * z.powi(5) + 17.0 * z.powi(3) - 15.0 * z) / (384.0 * n.powi(3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use petri_core::{Delay, PlaceId, TokenTime};

    /// A queue with one server: clients come every 1 on average, served in `mean`.
    fn queue(mean: f64) -> Net {
        let mut net = Net::new("queue");
        let [ready, line, free, done] = [1, 0, 1, 0].map(|n| net.add_place("", n));
        let (come, serve) = (net.add_transition("", 0), net.add_transition("", 0));
        net[come].delay = Delay::Exponential { mean: 1.0 };
        net[serve].delay = Delay::Exponential { mean };
        net.add_input(ready, come, 1, "standard");
        net.add_output(come, ready, 1);
        net.add_output(come, line, 1);
        net.add_input(line, serve, 1, "standard");
        net.add_input(free, serve, 1, "standard");
        net.add_output(serve, free, 1);
        net.add_output(serve, done, 1);
        net.token_times = vec![TokenTime::new(PlaceId(1), PlaceId(3))];
        net
    }

    fn series(nets: Vec<Net>) -> Series {
        Series {
            nets,
            runs: 12,
            seed: 5,
            end: 4000.0,
            warmup: 500.0,
            most_steps: u64::MAX,
        }
    }

    #[test]
    fn a_series_gives_the_same_on_any_number_of_threads_and_agrees_with_the_theory() {
        let registry = ArcKindRegistry::with_builtins();
        let means = [0.3, 0.5, 0.7];
        let series = series(means.map(queue).to_vec());
        let done = AtomicUsize::new(0);
        let one = series.run(&registry, 1, &done, &|| false).unwrap();
        assert_eq!(done.load(Ordering::Relaxed), 36);
        let many = series.run(&registry, 7, &done, &|| false).unwrap();
        assert_eq!(one, many);
        for (mean, runs) in means.iter().zip(&one) {
            let time = Estimate::of(runs.iter().map(|r| r.times[0].mean));
            let theory = mean / (1.0 - mean);
            // Thrice the half width of the 95 % interval: by chance almost never.
            assert!((time.mean - theory).abs() < 3.0 * time.error, "{time:?}");
            assert!(time.error < 0.1 * theory);
        }
    }

    #[test]
    fn a_series_stops_when_asked_and_tells_what_went_wrong() {
        let registry = ArcKindRegistry::with_builtins();
        let done = AtomicUsize::new(0);
        let mut nets = vec![queue(0.5), queue(0.5)];
        let stopped = series(nets.clone()).run(&registry, 2, &done, &|| true);
        assert_eq!(stopped, Err(SeriesError::Stopped));
        let mut short = series(nets.clone());
        short.most_steps = 10;
        let long = short.run(&registry, 2, &done, &|| false);
        assert!(matches!(long, Err(SeriesError::TooLong(_))), "{long:?}");
        nets[1].transitions[0].delay = Delay::Constant { value: 0.0 };
        let wrong = series(nets).run(&registry, 2, &done, &|| false);
        assert!(matches!(wrong, Err(SeriesError::Run(1, _))), "{wrong:?}");
    }

    #[test]
    fn a_run_is_followed_part_by_part() {
        let registry = ArcKindRegistry::with_builtins();
        let mut series = series(vec![queue(0.5)]);
        series.warmup = 0.0;
        let done = AtomicUsize::new(0);
        let whole = series.run(&registry, 3, &done, &|| false).unwrap();
        let tell = |run: &RunOutcome| (run.statistics.period, run.times[0], run.statistics.clone());
        let parts = (series.follow(8, &registry, 3, &done, &|| false, &tell)).unwrap();
        assert_eq!((parts.len(), parts[0].len()), (1, 12));
        for (parts, whole) in parts[0].iter().zip(&whole[0]) {
            let ends: Vec<f64> = parts.iter().map(|p| p.0).collect();
            assert_eq!(ends[..2], [500.0, 1000.0]);
            // Stopping on the way changes nothing.
            assert_eq!(parts[7].1, whole.times[0]);
            assert_eq!(parts[7].2.transitions, whole.statistics.transitions);
        }
    }

    #[test]
    fn the_error_of_a_mean_is_by_the_tables() {
        let of = Estimate::of([1.0, 2.0, 3.0, 4.0, 5.0, f64::NAN]);
        assert_eq!((of.runs, of.mean), (5, 3.0));
        assert!((of.deviation - 1.5811).abs() < 1e-4);
        assert!((of.error - 1.9632).abs() < 1e-3, "{of:?}");
        for (degrees, value) in [(11, 2.201), (20, 2.086), (30, 2.042), (120, 1.980)] {
            assert!((student(degrees) - value).abs() < 2e-3, "{degrees}");
        }
        // Of intervals of 95 %, about so many cover the true mean.
        let mut rng = crate::rng::Rng::new(3);
        let covered = (0..4000)
            .filter(|_| {
                let law = Delay::Normal {
                    mean: 50.0,
                    deviation: 4.0,
                };
                let of = Estimate::of((0..6).map(|_| law.sample(&mut || rng.unit())));
                (of.mean - 50.0).abs() <= of.error
            })
            .count();
        assert!((3740..=3860).contains(&covered), "{covered} of 4000");
    }
}
