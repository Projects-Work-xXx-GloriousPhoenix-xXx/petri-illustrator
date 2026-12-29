//! What a series tells of its runs: a quantity of a place, a transition or a way of tokens.

use crate::diagram::{place_id, transition_id};
use crate::i18n::tr;
use petri_core::{Net, PlaceId, TransitionId};
use petri_sim::{Estimate, RunOutcome};

/// The kinds of quantities; those of one kind are drawn in one chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    MeanTokens,
    MostTokens,
    Busy,
    Ended,
    TokenTime,
    LongestTime,
}

impl Kind {
    pub(crate) const ALL: [Self; 6] = [
        Self::MeanTokens,
        Self::MostTokens,
        Self::Busy,
        Self::Ended,
        Self::TokenTime,
        Self::LongestTime,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::MeanTokens => tr("Mean tokens"),
            Self::MostTokens => tr("Most tokens"),
            Self::Busy => tr("Mean firings in progress"),
            Self::Ended => tr("Ended firings"),
            Self::TokenTime => tr("Mean time of tokens"),
            Self::LongestTime => tr("Longest time of tokens"),
        }
    }

    /// What it may be of, by name.
    pub(crate) fn choices(self, net: &Net) -> Vec<(usize, String)> {
        let (numbers, short, full): (Vec<usize>, Vec<String>, Vec<String>) = match self {
            Self::MeanTokens | Self::MostTokens => {
                let places: Vec<usize> = (0..net.places.len())
                    .filter(|&i| net.places[i].reference.is_none())
                    .collect();
                let names = |of: &dyn Fn(PlaceId) -> String| {
                    places.iter().map(|&i| of(place_id(i))).collect()
                };
                let short = names(&|p| net.place_name(p).to_owned());
                let full = names(&|p| net.qualified_place_name(p));
                (places, short, full)
            }
            Self::Busy | Self::Ended => {
                let all = 0..net.transitions.len();
                let full = |i| net.qualified_transition_name(transition_id(i));
                (
                    all.clone().collect(),
                    net.transitions.iter().map(|t| t.name.clone()).collect(),
                    all.map(full).collect(),
                )
            }
            Self::TokenTime | Self::LongestTime => {
                let names: Vec<String> = (net.token_times.iter())
                    .map(|t| net.token_time_name(t))
                    .collect();
                ((0..names.len()).collect(), names.clone(), names)
            }
        };
        let names = crate::tree_ui::names(short, full);
        numbers.into_iter().zip(names).collect()
    }
}

/// One quantity: the kind, and the number of what it is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Quantity {
    pub(crate) kind: Kind,
    pub(crate) of: usize,
}

impl Quantity {
    /// Of a node in the net, or in a way of tokens.
    pub(crate) fn exists(self, net: &Net) -> bool {
        match self.kind {
            Kind::MeanTokens | Kind::MostTokens => {
                (net.places.get(self.of)).is_some_and(|p| p.reference.is_none())
            }
            Kind::Busy | Kind::Ended => self.of < net.transitions.len(),
            Kind::TokenTime | Kind::LongestTime => self.of < net.token_times.len(),
        }
    }

    /// What it is in a run; not a number if there is nothing to tell.
    #[allow(clippy::cast_precision_loss)]
    fn of_run(self, run: &RunOutcome) -> f64 {
        let place = || run.statistics.places.get(self.of);
        let transition = || run.statistics.transitions.get(self.of);
        let time = || run.times.get(self.of).filter(|t| t.count > 0);
        match self.kind {
            Kind::MeanTokens => place().map(|p| p.mean),
            Kind::MostTokens => place().map(|p| p.max as f64),
            Kind::Busy => transition().map(|t| t.busy),
            Kind::Ended => transition().map(|t| t.ends as f64),
            Kind::TokenTime => time().map(|t| t.mean),
            Kind::LongestTime => time().map(|t| t.most),
        }
        .unwrap_or(f64::NAN)
    }

    pub(crate) fn estimate(self, runs: &[RunOutcome]) -> Estimate {
        Estimate::of(runs.iter().map(|run| self.of_run(run)))
    }

    /// What it is of, in the net the runs were of.
    pub(crate) fn name(self, net: &Net) -> String {
        match self.kind {
            Kind::MeanTokens | Kind::MostTokens => net.qualified_place_name(PlaceId(id(self.of))),
            Kind::Busy | Kind::Ended => net.qualified_transition_name(TransitionId(id(self.of))),
            Kind::TokenTime | Kind::LongestTime => {
                (net.token_times.get(self.of)).map_or(String::new(), |t| net.token_time_name(t))
            }
        }
    }
}

fn id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}
