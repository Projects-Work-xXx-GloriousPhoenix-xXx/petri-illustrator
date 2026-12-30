//! When what a net shows no longer depends on how it began: the warm-up to leave out.

use crate::Estimate;

/// How a quantity goes on in time, over several runs together.
#[derive(Debug, Clone, PartialEq)]
pub struct Settling {
    /// Its mean over the runs in each of equal parts of the time; not a number where there is
    /// nothing to tell.
    pub curve: Vec<f64>,
    /// From which part on it is settled; `None` if it is not by the middle of the time, or goes on
    /// growing or falling after it.
    pub from: Option<usize>,
}

/// From what each run had come to after each part, as a sum and the weight it is divided by for a
/// mean (such as the time).
#[must_use]
pub fn settling(runs: &[Vec<[f64; 2]>]) -> Settling {
    let parts = runs.iter().map(Vec::len).min().unwrap_or(0);
    // The mean of a run from the end of part `a` to that of part `b`, both counted from 1.
    let between = |run: &[[f64; 2]], a: usize, b: usize| {
        let at = |k: usize| k.checked_sub(1).map_or([0.0; 2], |k| run[k]);
        let ([s0, w0], [s1, w1]) = (at(a), at(b));
        [s1 - s0, w1 - w0]
    };
    let ratio = |[s, w]: [f64; 2]| if w > 0.0 { s / w } else { f64::NAN };
    let curve: Vec<f64> = (0..parts)
        .map(|k| {
            let all = (runs.iter())
                .map(|run| between(run, k, k + 1))
                .fold([0.0; 2], |a, b| [a[0] + b[0], a[1] + b[1]]);
            ratio(all)
        })
        .collect();
    // Not before it has come to its level: with much chance in it, the rule alone cuts too early.
    let from = cut(&curve).zip(reached(&curve)).map(|(a, b)| a.max(b));
    let from = from.filter(|_| {
        // Whether the last quarter differs from the one before: by more than chance does, and
        // enough to matter.
        let (a, b) = (parts / 2, parts * 3 / 4);
        let of = |from, to| move |run: &Vec<[f64; 2]>| ratio(between(run, from, to));
        let change = Estimate::of(runs.iter().map(|r| of(b, parts)(r) - of(a, b)(r)));
        let level = Estimate::of(runs.iter().map(of(a, parts))).mean.abs();
        change.mean.abs() <= 1.5 * change.error || change.mean.abs() <= 0.02 * level
    });
    Settling { curve, from }
}

/// The part in which the curve, smoothed over a few, first comes to the mean of its second half
/// or crosses it; `None` if that is not before the middle.
fn reached(curve: &[f64]) -> Option<usize> {
    const AROUND: usize = 2;
    let mean = |values: &[f64]| {
        let there = || values.iter().filter(|v| v.is_finite());
        #[allow(clippy::cast_precision_loss)]
        let n = there().count() as f64;
        there().sum::<f64>() / n
    };
    let level = mean(&curve[curve.len() / 2..]);
    let mut before: Option<f64> = None;
    (0..curve.len() / 2).find(|&k| {
        let near = &curve[k.saturating_sub(AROUND)..(k + AROUND + 1).min(curve.len())];
        let from_it = mean(near) - level;
        if from_it.is_nan() {
            return false;
        }
        let crossed = before.is_some_and(|b| b * from_it <= 0.0);
        before = Some(from_it);
        crossed || from_it.abs() <= 0.02 * level.abs()
    })
}

/// The part from which on the mean of the rest is told best: where the squared differences from it,
/// divided by the square of their number, are least (White's rule of the marginal standard error).
/// `None` if that is as late as the middle, where the rule says nothing any more.
fn cut(curve: &[f64]) -> Option<usize> {
    let most = curve.len() / 2;
    let error = |from: usize| {
        let rest: Vec<f64> = (curve[from..].iter().copied())
            .filter(|v| v.is_finite())
            .collect();
        #[allow(clippy::cast_precision_loss)]
        let n = rest.len() as f64;
        let mean = rest.iter().sum::<f64>() / n;
        let squares = rest.iter().map(|v| (v - mean).powi(2)).sum::<f64>();
        // All alike but for rounding.
        if squares <= 1e-18 * n * mean * mean {
            0.0
        } else {
            squares / (n * n)
        }
    };
    let best = (0..=most)
        .map(|from| (from, error(from)))
        .filter(|(_, e)| e.is_finite())
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    (best.0 < most).then_some(best.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    /// Runs of 200 parts, each of weight 1, around `level`, with noise.
    fn runs(level: impl Fn(f64) -> f64) -> Vec<Vec<[f64; 2]>> {
        (0..20)
            .map(|seed| {
                let mut rng = Rng::new(seed);
                let mut sum = 0.0;
                (0..200)
                    .map(|k| {
                        sum += level(f64::from(k)) + rng.unit() - 0.5;
                        [sum, f64::from(k + 1)]
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_start_that_fades_is_cut_off() {
        let faded = settling(&runs(|t| 10.0 * (1.0 - (-t / 10.0).exp())));
        // After three to seven times the ten in which the rest falls to a third.
        let from = faded.from.expect("it settles");
        assert!((30..=70).contains(&from), "{from}");
        assert!((faded.curve[150] - 10.0).abs() < 0.5);
        // What is settled from the start needs next to no warm-up.
        let level = settling(&runs(|_| 10.0)).from.expect("it settles");
        assert!(level < 40, "{level}");
        assert_eq!(
            settling(&[vec![[1.0, 1.0], [2.0, 2.0], [3.0, 3.0], [4.0, 4.0]]]).from,
            Some(0)
        );
    }

    #[test]
    fn what_goes_on_growing_never_settles() {
        assert_eq!(settling(&runs(|t| t / 10.0)).from, None);
        assert_eq!(
            settling(&runs(|t| 10.0 * (1.0 - (-t / 150.0).exp()))).from,
            None
        );
        assert_eq!(settling(&[]).from, None);
    }

    #[test]
    fn parts_with_nothing_in_them_do_not_count() {
        let mut runs = runs(|_| 10.0);
        for run in &mut runs {
            // Nothing in the first three parts.
            for part in run.iter_mut().take(3) {
                *part = [0.0, 0.0];
            }
        }
        let of = settling(&runs);
        assert!(of.curve[0].is_nan() && of.from.is_some());
    }
}
