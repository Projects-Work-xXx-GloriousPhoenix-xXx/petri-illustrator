//! Which law of distribution collected values follow: the parameters of each law from the values,
//! and how well it fits them, by Pearson's chi-squared test.

use petri_core::Delay;

/// The fewest values to tell anything of a law.
pub const FEWEST: usize = 50;

/// The least probability of the test at which a law is said to fit (the usual level of 5 %).
pub const LEVEL: f64 = 0.05;

/// A law that values may follow.
#[derive(Debug, Clone, PartialEq)]
pub enum Law {
    /// One a delay may have too.
    Delay(Delay),
    /// Like the Erlang one, with a shape that need not be whole.
    Gamma {
        mean: f64,
        shape: f64,
    },
    /// Its logarithm is normal, with this mean and deviation.
    Lognormal {
        mean: f64,
        deviation: f64,
    },
    Weibull {
        scale: f64,
        shape: f64,
    },
}

/// A law with parameters taken from values, and how far they are from it.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    pub law: Law,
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

/// The exponential, normal, uniform, Erlang, gamma, lognormal and Weibull laws for `values`, the
/// one that fits best first; of those that fit, the ones a delay may have go before the others,
/// which have them as special cases.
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
    let positive = if least > 0.0 {
        laws_of_positive(&sorted, mean).to_vec()
    } else {
        Vec::new()
    };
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
        .map(|(law, parameters)| (Law::Delay(law), parameters))
        .chain(positive.into_iter().map(|law| (law, 2)))
        .map(|(law, parameters)| compare(law, parameters, &sorted))
        .collect();
    fitted.sort_by(|a, b| {
        let hopeless = |f: &Fitted| f.probability < 1e-9;
        let rank = |f: &Fitted| match f.law {
            _ if !f.fits() => 2,
            Law::Delay(_) => 0,
            _ => 1,
        };
        if rank(a) != rank(b) {
            rank(a).cmp(&rank(b))
        } else if hopeless(a) && hopeless(b) {
            a.distance.total_cmp(&b.distance)
        } else {
            b.probability.total_cmp(&a.probability)
        }
    });
    fitted
}

/// The laws only values above zero may have, by the greatest likelihood.
fn laws_of_positive(values: &[f64], mean: f64) -> [Law; 3] {
    #[allow(clippy::cast_precision_loss)]
    let n = values.len() as f64;
    let logs: Vec<f64> = values.iter().map(|v| v.ln()).collect();
    let middle = logs.iter().sum::<f64>() / n;
    let deviation = (logs.iter().map(|l| (l - middle).powi(2)).sum::<f64>() / n).sqrt();
    // ln k − ψ(k) falls as k grows; it is to be ln of the mean less the mean of the logarithms.
    let wanted = (mean.ln() - middle).max(1e-12);
    let (mut low, mut high) = (1e-3_f64, 1e9_f64);
    for _ in 0..100 {
        let k = (low * high).sqrt();
        if k.ln() - digamma(k) > wanted {
            low = k;
        } else {
            high = k;
        }
    }
    // By Newton's method, from the shape the deviation of the logarithms gives.
    let mut shape = 1.2825 / deviation;
    let mut mean_power = 1.0;
    for _ in 0..50 {
        let (mut s0, mut s1, mut s2) = (0.0, 0.0, 0.0);
        for l in &logs {
            let l = l - middle;
            let power = (shape * l).exp();
            s0 += power;
            s1 += power * l;
            s2 += power * l * l;
        }
        mean_power = s0 / n;
        let off = s1 / s0 - 1.0 / shape;
        let slope = s2 / s0 - (s1 / s0).powi(2) + 1.0 / (shape * shape);
        let next = (shape - off / slope).max(shape / 2.0);
        let done = (next - shape).abs() < 1e-9 * shape;
        shape = next;
        if done {
            break;
        }
    }
    [
        Law::Gamma { mean, shape: low },
        Law::Lognormal {
            mean: middle,
            deviation,
        },
        Law::Weibull {
            scale: (middle + mean_power.ln() / shape).exp(),
            shape,
        },
    ]
}

/// ψ(x), the derivative of ln Γ(x), for x > 0.
fn digamma(mut x: f64) -> f64 {
    let mut less = 0.0;
    while x < 12.0 {
        less += 1.0 / x;
        x += 1.0;
    }
    let r = 1.0 / (x * x);
    x.ln() - 0.5 / x - r * (1.0 / 12.0 - r * (1.0 / 120.0 - r / 252.0)) - less
}

fn compare(law: Law, parameters: u32, sorted: &[f64]) -> Fitted {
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
fn below(law: &Law, x: f64) -> f64 {
    let normal = |z: f64| 0.5 + gamma_part(0.5, z * z / 2.0) / 2.0 * z.signum();
    let law = match law {
        Law::Delay(law) => law,
        _ if x <= 0.0 => return 0.0,
        Law::Gamma { mean, shape } => return gamma_part(*shape, shape * x / mean),
        Law::Lognormal { mean, deviation } => return normal((x.ln() - mean) / deviation),
        Law::Weibull { scale, shape } => return 1.0 - (-(x / scale).powf(*shape)).exp(),
    };
    let part = match law {
        Delay::Exponential { mean } => 1.0 - (-x / mean).exp(),
        Delay::Normal { mean, deviation } => normal((x - mean) / deviation),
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
pub fn density(law: &Law, x: f64) -> f64 {
    let gamma = |mean: f64, k: f64| {
        let rate = k / mean;
        (k * rate.ln() + (k - 1.0) * x.ln() - rate * x - ln_gamma(k)).exp()
    };
    let bell = |z: f64| (-z * z / 2.0).exp() / std::f64::consts::TAU.sqrt();
    let law = match law {
        Law::Delay(law) => law,
        _ if x <= 0.0 => return 0.0,
        Law::Gamma { mean, shape } => return gamma(*mean, *shape),
        Law::Lognormal { mean, deviation } => {
            return bell((x.ln() - mean) / deviation) / (deviation * x);
        }
        Law::Weibull { scale, shape } => {
            let part = x / scale;
            return shape / scale * part.powf(shape - 1.0) * (-part.powf(*shape)).exp();
        }
    };
    match law {
        _ if x < 0.0 && !matches!(law, Delay::Normal { .. }) => 0.0,
        Delay::Exponential { mean } => (-x / mean).exp() / mean,
        Delay::Normal { mean, deviation } => bell((x - mean) / deviation) / deviation,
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
            gamma(*mean, k)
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
mod tests;
