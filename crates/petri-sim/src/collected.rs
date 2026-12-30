//! Values collected one by one in a run: their mean and spread, and a sample of them.

use crate::rng::Rng;

/// How many values are kept; of more, a random sample of this size.
const KEPT: usize = 100_000;

/// The number, mean, spread and range of values, and the values themselves (of very many, a
/// random sample).
#[derive(Debug, Clone, PartialEq)]
pub struct Collected {
    count: u64,
    mean: f64,
    /// The sum of the squares of the differences from the mean.
    squares: f64,
    least: f64,
    most: f64,
    kept: Vec<f64>,
    /// Its own, so that measuring changes nothing in the run.
    rng: Rng,
}

impl Default for Collected {
    fn default() -> Self {
        Self {
            count: 0,
            mean: 0.0,
            squares: 0.0,
            least: f64::INFINITY,
            most: f64::NEG_INFINITY,
            kept: Vec::new(),
            rng: Rng::new(1),
        }
    }
}

/// Numbers that describe collected values.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Summary {
    pub count: u64,
    pub mean: f64,
    /// The standard deviation, of the values as a sample; 0 for fewer than two.
    pub deviation: f64,
    pub least: f64,
    pub most: f64,
}

impl Collected {
    pub(crate) fn push(&mut self, value: f64) {
        self.count += 1;
        #[allow(clippy::cast_precision_loss)]
        let n = self.count as f64;
        let off = value - self.mean;
        self.mean += off / n;
        self.squares += off * (value - self.mean);
        self.least = self.least.min(value);
        self.most = self.most.max(value);
        if self.kept.len() < KEPT {
            self.kept.push(value);
            return;
        }
        // Every value so far is as likely to be kept.
        let at = (self
            .rng
            .below(usize::try_from(self.count).unwrap_or(usize::MAX)))
        .min(KEPT);
        if let Some(kept) = self.kept.get_mut(at) {
            *kept = value;
        }
    }

    /// Those of `other` too, as the runs of a series are taken together.
    pub fn append(&mut self, other: &Self) {
        if other.count == 0 {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let (a, b) = (self.count as f64, other.count as f64);
        let off = other.mean - self.mean;
        self.squares += other.squares + off * off * a * b / (a + b);
        self.mean += off * b / (a + b);
        self.count += other.count;
        self.least = self.least.min(other.least);
        self.most = self.most.max(other.most);
        self.kept.extend(&other.kept);
        while self.kept.len() > KEPT {
            let at = self.rng.below(self.kept.len());
            self.kept.swap_remove(at);
        }
    }

    /// Keeps at most `most` of the values themselves, chosen at random.
    pub fn thin(&mut self, most: usize) {
        while self.kept.len() > most {
            let at = self.rng.below(self.kept.len());
            self.kept.swap_remove(at);
        }
        self.kept.shrink_to_fit();
    }

    /// Those of several runs together. Of the values themselves each gives the same part, so that
    /// a run with more of them counts for more.
    #[must_use]
    pub fn together<'a>(all: impl Iterator<Item = &'a Self> + Clone) -> Self {
        #[allow(clippy::cast_precision_loss)]
        let part = (all.clone().filter(|c| c.count > 0))
            .map(|c| c.kept.len() as f64 / c.count as f64)
            .fold(1.0, f64::min);
        let mut together = Self::default();
        for one in all {
            let mut one = one.clone();
            #[allow(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss
            )]
            one.thin((part * one.count as f64).round() as usize);
            together.append(&one);
        }
        together
    }

    /// All that is known of the values but the values themselves, to be written to a file: the
    /// mean, the sum of the squares of the differences from it, the least and the most.
    #[must_use]
    pub fn parts(&self) -> [f64; 4] {
        [self.mean, self.squares, self.least, self.most]
    }

    /// As it was when [`Self::count`], [`Self::parts`] and [`Self::values`] were written.
    #[must_use]
    pub fn from_parts(
        count: u64,
        [mean, squares, least, most]: [f64; 4],
        values: Vec<f64>,
    ) -> Self {
        Self {
            count,
            mean,
            squares,
            least,
            most,
            kept: values,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn count(&self) -> u64 {
        self.count
    }

    /// The values, at most a hundred thousand of them, in no order.
    #[must_use]
    pub fn values(&self) -> &[f64] {
        &self.kept
    }

    #[must_use]
    pub fn summary(&self) -> Summary {
        if self.count == 0 {
            return Summary::default();
        }
        #[allow(clippy::cast_precision_loss)]
        let deviation = if self.count > 1 {
            (self.squares / (self.count - 1) as f64).max(0.0).sqrt()
        } else {
            0.0
        };
        Summary {
            count: self.count,
            mean: self.mean,
            deviation,
            least: self.least,
            most: self.most,
        }
    }
}

/// How many of `values` are in each of `bins` equal intervals from `least` to `most`.
#[must_use]
pub fn histogram(values: &[f64], least: f64, most: f64, bins: usize) -> Vec<u64> {
    let mut counts = vec![0; bins.max(1)];
    let last = counts.len() - 1;
    for value in values {
        let part = (value - least) / (most - least);
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let bin = (part * counts.len() as f64).max(0.0) as usize;
        counts[bin.min(last)] += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * (1.0 + b.abs())
    }

    #[test]
    fn of_runs_together_each_gives_its_part() {
        let of = |value: f64, count: usize, kept: usize| {
            let mut one = Collected::default();
            (0..count).for_each(|_| one.push(value));
            one.thin(kept);
            one
        };
        let runs = [of(1.0, 3000, 100), of(4.0, 1000, 100), Collected::default()];
        let all = Collected::together(runs.iter());
        assert_eq!(all.count(), 4000);
        assert!((all.summary().mean - 1.75).abs() < 1e-9);
        let ones = all.values().iter().filter(|v| **v == 1.0).count();
        assert_eq!((ones, all.values().len()), (100, 133));
    }

    #[test]
    fn a_summary_is_of_all_the_values_however_they_were_put_together() {
        let values = [3.0, 5.0, 4.0, 8.0, 0.0];
        let mut whole = Collected::default();
        values.iter().for_each(|&v| whole.push(v));
        let (mut a, mut b) = (Collected::default(), Collected::default());
        values[..2].iter().for_each(|&v| a.push(v));
        values[2..].iter().for_each(|&v| b.push(v));
        a.append(&b);
        a.append(&Collected::default());
        for s in [whole.summary(), a.summary()] {
            assert_eq!((s.count, s.least, s.most), (5, 0.0, 8.0));
            assert!(
                close(s.mean, 4.0) && close(s.deviation, 8.5_f64.sqrt()),
                "{s:?}"
            );
        }
        assert_eq!(a.values(), values);
        assert_eq!(histogram(&values, 0.0, 8.0, 4), [1, 1, 2, 1]);
    }

    #[test]
    fn of_very_many_values_a_fair_sample_is_kept() {
        let mut all = Collected::default();
        let n = 5 * u32::try_from(KEPT).unwrap();
        (0..n).for_each(|i| all.push(f64::from(i)));
        assert_eq!((all.count(), all.values().len()), (u64::from(n), KEPT));
        #[allow(clippy::cast_precision_loss)]
        let mean = all.values().iter().sum::<f64>() / KEPT as f64;
        assert!((mean / all.summary().mean - 1.0).abs() < 0.01, "{mean}");
    }
}
