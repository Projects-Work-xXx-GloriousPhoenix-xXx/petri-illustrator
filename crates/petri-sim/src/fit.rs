//! Which law of distribution collected values follow: the parameters of each law from the values,
//! and how well it fits them, by Pearson's chi-squared test.

use petri_core::Delay;

/// The fewest values to tell anything of a law.
pub const FEWEST: usize = 50;

/// The least probability of the test at which a law is said to fit (the usual level of 5 %).
pub const LEVEL: f64 = 0.05;

/// A law with parameters taken from values, and how far they are from it.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    pub law: Delay,
    /// Pearson's statistic χ² over intervals of equal probability.
    pub chi_squared: f64,
    /// Its degrees of freedom: the intervals without one and without the parameters of the law.
    pub degrees: u32,
    /// How likely values of this law would be at least as far from it.
    pub probability: f64,
    /// The largest difference between the distribution functions (that of Kolmogorov and Smirnov).
    pub distance: f64,
}

impl Fitted {
    /// Whether the values do not contradict the law at [`LEVEL`].
    #[must_use]
    pub fn fits(&self) -> bool {
        self.probability >= LEVEL
    }
}

/// The exponential, normal, uniform and Erlang laws for `values`, the one that fits best first.
/// Empty if there are fewer than [`FEWEST`] of them, or they are all alike.
#[must_use]
pub fn fit(values: &[f64]) -> Vec<Fitted> {
    if values.len() < FEWEST || values.iter().any(|v| !v.is_finite()) {
        return Vec::new();
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    #[allow(clippy::cast_precision_loss)]
    let n = sorted.len() as f64;
    let mean = sorted.iter().sum::<f64>() / n;
    let variance = sorted.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0);
    let (least, most) = (sorted[0], sorted[sorted.len() - 1]);
    if mean <= 0.0 || most - least <= 1e-9 * mean {
        return Vec::new();
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let shape = (mean * mean / variance).round().clamp(1.0, 1e4) as u32;
    let mut laws = vec![
        (Delay::Exponential { mean }, 1),
        (
            Delay::Normal {
                mean,
                deviation: variance.sqrt(),
            },
            2,
        ),
        (
            Delay::Uniform {
                mean: f64::midpoint(least, most),
                // The ends lie a little beyond the values.
                spread: (most - least) / 2.0 * (n + 1.0) / (n - 1.0),
            },
            2,
        ),
    ];
    // Of shape 1 it is the exponential one.
    if shape > 1 {
        laws.push((Delay::Erlang { mean, shape }, 2));
    }
    let mut fitted: Vec<Fitted> = (laws.into_iter())
        .map(|(law, parameters)| compare(law, parameters, &sorted))
        .collect();
    fitted.sort_by(|a, b| {
        let hopeless = |f: &Fitted| f.probability < 1e-9;
        if hopeless(a) && hopeless(b) {
            a.distance.total_cmp(&b.distance)
        } else {
            b.probability.total_cmp(&a.probability)
        }
    });
    fitted
}

fn compare(law: Delay, parameters: u32, sorted: &[f64]) -> Fitted {
    #[allow(clippy::cast_precision_loss)]
    let n = sorted.len() as f64;
    // More intervals for more values, with at least 5 values expected in each.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let intervals = (2.0 * n.powf(0.4)).min(n / 5.0).clamp(5.0, 60.0) as u32;
    let mut counts = vec![0.0; intervals as usize];
    let mut distance: f64 = 0.0;
    for (i, &value) in sorted.iter().enumerate() {
        let below = below(&law, value);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let interval = (below * f64::from(intervals)) as usize;
        counts[interval.min(intervals as usize - 1)] += 1.0;
        #[allow(clippy::cast_precision_loss)]
        let (before, after) = (i as f64 / n, (i + 1) as f64 / n);
        distance = distance.max(below - before).max(after - below);
    }
    let expected = n / f64::from(intervals);
    let chi_squared = (counts.iter())
        .map(|c| (c - expected).powi(2) / expected)
        .sum();
    let degrees = intervals - 1 - parameters;
    Fitted {
        law,
        chi_squared,
        degrees,
        probability: 1.0 - gamma_part(f64::from(degrees) / 2.0, chi_squared / 2.0),
        distance,
    }
}

/// The probability of a value below `x`, for the laws that are fitted; 0 for the others.
fn below(law: &Delay, x: f64) -> f64 {
    let part = match law {
        Delay::Exponential { mean } => 1.0 - (-x / mean).exp(),
        Delay::Normal { mean, deviation } => {
            let z = (x - mean) / deviation;
            let half = gamma_part(0.5, z * z / 2.0) / 2.0;
            0.5 + half * z.signum()
        }
        Delay::Uniform { mean, spread } => (x - mean + spread) / (2.0 * spread),
        Delay::Erlang { mean, shape } => {
            let k = f64::from(*shape);
            gamma_part(k, (k * x / mean).max(0.0))
        }
        Delay::Constant { .. } | Delay::Empirical { .. } => 0.0,
    };
    part.clamp(0.0, 1.0)
}

/// The density of the laws that are fitted at `x`; 0 for the others.
#[must_use]
pub fn density(law: &Delay, x: f64) -> f64 {
    match law {
        _ if x < 0.0 && !matches!(law, Delay::Normal { .. }) => 0.0,
        Delay::Exponential { mean } => (-x / mean).exp() / mean,
        Delay::Normal { mean, deviation } => {
            let z = (x - mean) / deviation;
            (-z * z / 2.0).exp() / (deviation * std::f64::consts::TAU.sqrt())
        }
        Delay::Uniform { mean, spread } => {
            if (x - mean).abs() <= *spread {
                0.5 / spread
            } else {
                0.0
            }
        }
        Delay::Erlang { mean, shape } => {
            let k = f64::from(*shape);
            let rate = k / mean;
            if x <= 0.0 {
                return if *shape == 1 { rate } else { 0.0 };
            }
            (k * rate.ln() + (k - 1.0) * x.ln() - rate * x - ln_gamma(k)).exp()
        }
        Delay::Constant { .. } | Delay::Empirical { .. } => 0.0,
    }
}

/// ln Γ(x) for x > 0 (Stirling's series, the argument first made large enough for it).
fn ln_gamma(mut x: f64) -> f64 {
    let mut less = 0.0;
    while x < 12.0 {
        less += x.ln();
        x += 1.0;
    }
    let r = 1.0 / (x * x);
    let series = (1.0 / 12.0 - r * (1.0 / 360.0 - r * (1.0 / 1260.0 - r / 1680.0))) / x;
    (x - 0.5) * x.ln() - x + 0.5 * std::f64::consts::TAU.ln() + series - less
}

/// The regularized lower incomplete gamma function P(a, x): by its series where that is quick,
/// else by its continued fraction (Lentz's method).
fn gamma_part(a: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let front = (a * x.ln() - x - ln_gamma(a)).exp();
    if x < a + 1.0 {
        let (mut term, mut sum, mut k) = (1.0 / a, 1.0 / a, a);
        while term > sum * 1e-15 {
            k += 1.0;
            term *= x / k;
            sum += term;
        }
        return (front * sum).min(1.0);
    }
    let tiny = 1e-300;
    let mut b = x + 1.0 - a;
    let (mut c, mut d) = (1.0 / tiny, 1.0 / b);
    let mut fraction = d;
    for i in 1..10_000 {
        let i = f64::from(i);
        let an = -i * (i - a);
        b += 2.0;
        d = 1.0 / (an * d + b).abs().max(tiny).copysign(an * d + b);
        c = (b + an / c).abs().max(tiny).copysign(b + an / c);
        fraction *= d * c;
        if (d * c - 1.0).abs() < 1e-15 {
            break;
        }
    }
    (1.0 - front * fraction).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn sample(law: &Delay, n: usize, seed: u64) -> Vec<f64> {
        let mut rng = Rng::new(seed);
        (0..n).map(|_| law.sample(&mut || rng.unit())).collect()
    }

    #[test]
    fn the_functions_are_those_of_the_tables() {
        assert!((ln_gamma(5.0) - 24.0_f64.ln()).abs() < 1e-12);
        assert!((ln_gamma(0.5) - std::f64::consts::PI.sqrt().ln()).abs() < 1e-10);
        let normal = Delay::Normal {
            mean: 0.0,
            deviation: 1.0,
        };
        for (x, p) in [(0.0, 0.5), (1.96, 0.975_002), (-1.0, 0.158_655)] {
            assert!((below(&normal, x) - p).abs() < 1e-6, "{x}");
        }
        // The 95 % points of χ² with 1, 10 and 40 degrees of freedom.
        for (degrees, x) in [(1.0, 3.841_459), (10.0, 18.307_038), (40.0, 55.758_479)] {
            assert!((gamma_part(degrees / 2.0, x / 2.0) - 0.95).abs() < 1e-6);
        }
        // An Erlang law of two phases: 1 − e^−2x (1 + 2x).
        let erlang = Delay::Erlang {
            mean: 1.0,
            shape: 2,
        };
        let exact = 1.0 - (-3.0_f64).exp() * 4.0;
        assert!((below(&erlang, 1.5) - exact).abs() < 1e-12);
    }

    #[test]
    fn densities_add_up_to_one() {
        for law in [
            Delay::Exponential { mean: 2.0 },
            Delay::Normal {
                mean: 9.0,
                deviation: 1.5,
            },
            Delay::Uniform {
                mean: 5.0,
                spread: 2.0,
            },
            Delay::Erlang {
                mean: 4.0,
                shape: 5,
            },
        ] {
            let sum: f64 = (0..40_000)
                .map(|i| density(&law, f64::from(i) / 1000.0))
                .sum();
            assert!((sum / 1000.0 - 1.0).abs() < 0.001, "{law:?}: {sum}");
        }
    }

    #[test]
    fn the_law_the_values_are_of_is_found_with_its_parameters() {
        for (law, name) in [
            (Delay::Exponential { mean: 3.0 }, "exponential"),
            (
                Delay::Normal {
                    mean: 20.0,
                    deviation: 3.0,
                },
                "normal",
            ),
            (
                Delay::Uniform {
                    mean: 7.0,
                    spread: 2.0,
                },
                "uniform",
            ),
            (
                Delay::Erlang {
                    mean: 6.0,
                    shape: 3,
                },
                "erlang",
            ),
        ] {
            let found = fit(&sample(&law, 5000, 11));
            let best = &found[0];
            assert_eq!(
                std::mem::discriminant(&best.law),
                std::mem::discriminant(&law),
                "{name}: {found:?}"
            );
            assert!(best.fits() && !found[1].fits(), "{name}: {found:?}");
            assert!((best.law.mean() / law.mean() - 1.0).abs() < 0.05);
            if let Delay::Erlang { shape, .. } = best.law {
                assert_eq!(shape, 3);
            }
        }
    }

    /// Of a true law the test refuses about one sample of twenty, no more.
    #[test]
    fn a_true_law_is_refused_as_seldom_as_the_level_says() {
        let law = Delay::Exponential { mean: 1.0 };
        let refused = (0..400)
            .filter(|&seed| {
                let found = fit(&sample(&law, 500, seed));
                let own = |f: &&Fitted| matches!(f.law, Delay::Exponential { .. });
                !found.iter().find(own).unwrap().fits()
            })
            .count();
        assert!((8..=36).contains(&refused), "{refused} of 400");
    }

    #[test]
    fn values_that_say_nothing_get_no_law() {
        assert!(fit(&[1.0; 100]).is_empty());
        assert!(fit(&sample(&Delay::Exponential { mean: 1.0 }, FEWEST - 1, 1)).is_empty());
    }
}
