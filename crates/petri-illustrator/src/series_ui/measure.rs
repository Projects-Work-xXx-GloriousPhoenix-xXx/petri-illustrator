//! What a series tells of its runs: a quantity of a place, a transition or a way of tokens.

use crate::diagram::{place_id, transition_id};
use crate::i18n::tr;
use crate::token_colours::kind_name;
use petri_core::{Direction, Net, PlaceId, TransitionId};
use petri_sim::{Estimate, RunOutcome};

/// The kinds of quantities; those of one kind are drawn in one chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Kind {
    MeanTokens,
    MostTokens,
    Empty,
    Busy,
    Ended,
    Interrupted,
    TokenTime,
    TimeDeviation,
    ShortestTime,
    LongestTime,
}

/// What a kind of quantities is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Of {
    Place,
    Transition,
    /// A way of tokens, one of [`Net::token_times`].
    Way,
}

impl Kind {
    pub(crate) const ALL: [Self; 10] = [
        Self::MeanTokens,
        Self::MostTokens,
        Self::Empty,
        Self::TokenTime,
        Self::TimeDeviation,
        Self::ShortestTime,
        Self::LongestTime,
        Self::Busy,
        Self::Ended,
        Self::Interrupted,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::MeanTokens => tr("Mean tokens"),
            Self::MostTokens => tr("Most tokens"),
            Self::Empty => tr("Share of time empty"),
            Self::Busy => tr("Mean firings in progress"),
            Self::Ended => tr("Ended firings"),
            Self::Interrupted => tr("Interrupted firings"),
            Self::TokenTime => tr("Mean time of tokens"),
            Self::TimeDeviation => tr("Deviation of the time of tokens"),
            Self::ShortestTime => tr("Shortest time of tokens"),
            Self::LongestTime => tr("Longest time of tokens"),
        }
    }

    pub(crate) fn of(self) -> Of {
        match self {
            Self::MeanTokens | Self::MostTokens | Self::Empty => Of::Place,
            Self::Busy | Self::Ended | Self::Interrupted => Of::Transition,
            Self::TokenTime | Self::TimeDeviation | Self::ShortestTime | Self::LongestTime => {
                Of::Way
            }
        }
    }

    /// What it may be of, by name.
    pub(crate) fn choices(self, net: &Net) -> Vec<(usize, String)> {
        let (numbers, short, full): (Vec<usize>, Vec<String>, Vec<String>) = match self.of() {
            Of::Place => {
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
            Of::Transition => {
                let all = 0..net.transitions.len();
                let full = |i| net.qualified_transition_name(transition_id(i));
                (
                    all.clone().collect(),
                    net.transitions.iter().map(|t| t.name.clone()).collect(),
                    all.map(full).collect(),
                )
            }
            Of::Way => {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Quantity {
    pub(crate) kind: Kind,
    pub(crate) of: usize,
    /// Of the tokens of this kind only: 0 the plain ones, then the colours of the net.
    pub(crate) colour: Option<usize>,
    /// Of one copy of an object ×N, on average; else of all its copies together.
    #[serde(default)]
    pub(crate) one_copy: bool,
}

impl Quantity {
    /// Of the tokens of all colours.
    pub(crate) fn new(kind: Kind, of: usize) -> Self {
        Self {
            kind,
            of,
            colour: None,
            one_copy: false,
        }
    }

    /// All there are in `net`, of all tokens and of each kind.
    pub(super) fn all(net: &Net) -> Vec<Self> {
        let colours = || std::iter::once(None).chain((0..=net.colours.len()).map(Some));
        (Kind::ALL.into_iter())
            .flat_map(|kind| {
                let of = match kind.of() {
                    Of::Place => net.places.len(),
                    Of::Transition => net.transitions.len(),
                    Of::Way => net.token_times.len(),
                };
                (0..of).map(move |of| (kind, of))
            })
            .flat_map(|(kind, of)| {
                colours().flat_map(move |colour| {
                    [false, true].map(|one_copy| Self {
                        kind,
                        of,
                        colour,
                        one_copy,
                    })
                })
            })
            .filter(|q| q.exists(net))
            .collect()
    }

    /// Of a node in the net, or in a way of tokens.
    pub(crate) fn exists(self, net: &Net) -> bool {
        let coloured = net.has_coloured_tokens();
        (!self.one_copy || self.may_be_of_one_copy(net))
            && (self.colour).is_none_or(|k| coloured && k <= net.colours.len())
            && match self.kind.of() {
                Of::Place => (net.places.get(self.of)).is_some_and(|p| p.reference.is_none()),
                Of::Transition => self.of < net.transitions.len(),
                Of::Way => self.of < net.token_times.len(),
            }
    }

    /// Whether it may be told by the colour of the tokens; of a transition, only if it takes
    /// tokens of any colour.
    pub(crate) fn may_be_of_a_colour(self, net: &Net) -> bool {
        net.has_coloured_tokens()
            && (self.kind.of() != Of::Transition
                || (net.arcs.iter()).any(|a| {
                    a.transition.0 as usize == self.of
                        && a.direction == Direction::Input
                        && a.colours.any
                }))
    }

    /// Whether it may be told of one copy: it is of something in an object ×N, or in one whose
    /// count is a parameter.
    pub(crate) fn may_be_of_one_copy(self, net: &Net) -> bool {
        let object = match self.kind {
            // The most of one colour is not known for each copy.
            Kind::MostTokens if self.colour.is_some() => return false,
            Kind::MeanTokens | Kind::MostTokens => net.places.get(self.of).and_then(|p| p.object),
            Kind::Busy | Kind::Ended | Kind::Interrupted => {
                net.transitions.get(self.of).and_then(|t| t.object)
            }
            _ => return false,
        };
        // A shared place is one for all the copies of its object.
        let shared = self.kind.of() == Of::Place && net.places[self.of].shared;
        object.is_some_and(|object| {
            (std::iter::once(object).chain(net.ancestors(object)))
                .skip(usize::from(shared))
                .filter_map(|o| net.objects.get(o.0 as usize))
                .any(|o| o.count > 1 || o.count_symbol.is_some())
        })
    }

    /// How many copies of what it is of there were in a run.
    fn copies(self, run: &RunOutcome) -> f64 {
        let all = &run.statistics;
        let count = match self.kind.of() {
            Of::Place => all.places.get(self.of).and_then(|p| Some(p.copies?.count)),
            Of::Transition => (all.transitions.get(self.of)).and_then(|t| Some(t.copies?.count)),
            Of::Way => None,
        };
        f64::from(count.unwrap_or(1))
    }

    /// What it is in a run; not a number if there is nothing to tell.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn of_run(self, run: &RunOutcome) -> f64 {
        let all = &run.statistics;
        let place = || match self.colour {
            None => all.places.get(self.of),
            Some(k) => all.kinds.get(k)?.places.get(self.of),
        };
        let transition = || match self.colour {
            None => all.transitions.get(self.of),
            Some(k) => all.kinds.get(k)?.transitions.get(self.of)?.as_ref(),
        };
        let time = || {
            let times = match self.colour {
                None => &run.times,
                Some(k) => run.times_by_kind.get(k)?,
            };
            times.get(self.of).filter(|t| t.count > 0)
        };
        let value = match self.kind {
            Kind::MostTokens if self.one_copy => {
                return place().map_or(f64::NAN, |p| p.copies.map_or(p.max, |c| c.max) as f64);
            }
            Kind::MeanTokens => place().map(|p| p.mean),
            Kind::MostTokens => place().map(|p| p.max as f64),
            Kind::Empty => place().map(|p| p.empty),
            Kind::Busy => transition().map(|t| t.busy),
            Kind::Ended => transition().map(|t| t.ends as f64),
            Kind::Interrupted => transition().map(|t| t.interrupts as f64),
            Kind::TokenTime => time().map(|t| t.mean),
            Kind::TimeDeviation => time().map(|t| t.deviation),
            Kind::ShortestTime => time().map(|t| t.least),
            Kind::LongestTime => time().map(|t| t.most),
        }
        .unwrap_or(f64::NAN);
        if self.one_copy {
            value / self.copies(run)
        } else {
            value
        }
    }

    /// What a run has come to by now, as a sum and the weight it is divided by for the mean: the
    /// time, or for times of tokens, how many there were. Of the kinds that settle.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn come_to(self, run: &RunOutcome) -> [f64; 2] {
        let mean = self.of_run(run);
        let time = run.statistics.period;
        match self.kind {
            Kind::Ended | Kind::Interrupted => [mean, time],
            Kind::MeanTokens | Kind::MostTokens | Kind::Empty | Kind::Busy => [mean * time, time],
            Kind::TokenTime | Kind::TimeDeviation | Kind::ShortestTime | Kind::LongestTime => {
                let times = match self.colour {
                    None => Some(&run.times),
                    Some(k) => run.times_by_kind.get(k),
                };
                match times.and_then(|t| t.get(self.of)).filter(|t| t.count > 0) {
                    Some(t) => [t.mean * t.count as f64, t.count as f64],
                    None => [0.0, 0.0],
                }
            }
        }
    }

    pub(crate) fn estimate(self, runs: &[RunOutcome]) -> Estimate {
        Estimate::of(runs.iter().map(|run| self.of_run(run)))
    }

    /// What it is of, in the net the runs were of.
    pub(crate) fn name(self, net: &Net) -> String {
        let name = match self.kind.of() {
            Of::Place => net.qualified_place_name(PlaceId(id(self.of))),
            Of::Transition => net.qualified_transition_name(TransitionId(id(self.of))),
            Of::Way => {
                (net.token_times.get(self.of)).map_or(String::new(), |t| net.token_time_name(t))
            }
        };
        let name = match self.colour {
            Some(k) => format!("{name}, {}", kind_name(&net.colours, k)),
            None => name,
        };
        if self.one_copy {
            format!("{name}, {}", tr("one copy"))
        } else {
            name
        }
    }
}

fn id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}
