//! What a run tells: its events, its errors.

use super::MAX_STARTS_AT_ONE_MOMENT;
use crate::copies::MOST_NODES;
use petri_core::{Error, TransitionId};

/// Why a simulation could not go on.
#[derive(Debug, Clone, PartialEq)]
pub enum SimError {
    /// The net is not valid.
    Net(Error),
    /// Transitions with zero delay keep firing at this moment, so time cannot move on.
    /// `transitions` names the ones that were still firing when the run gave up.
    ZeroDelayLoop { time: f64, transitions: Vec<String> },
    /// So many firings start at one moment that the run would never get through them: a place
    /// holds a great many tokens and `transition` has no limit of channels.
    TooManyFirings { time: f64, transition: String },
    /// With all copies of the counted objects the net would have too many nodes.
    TooManyCopies,
}

impl std::fmt::Display for SimError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Net(e) => e.fmt(f),
            Self::ZeroDelayLoop { time, transitions } => write!(
                f,
                "{} keep firing with zero delay at time {time}, so time cannot move on; \
                 give one of them a delay",
                transitions.join(", ")
            ),
            Self::TooManyFirings { time, transition } => write!(
                f,
                "`{transition}` starts more than {MAX_STARTS_AT_ONE_MOMENT} firings at time \
                 {time}, too many to run; give it a number of channels, or fewer tokens to take"
            ),
            Self::TooManyCopies => write!(
                f,
                "with all the copies of its objects the net would have more than {MOST_NODES} \
                 places and transitions"
            ),
        }
    }
}

impl std::error::Error for SimError {}

impl From<Error> for SimError {
    fn from(e: Error) -> Self {
        Self::Net(e)
    }
}

/// How far a search for a condition got (see [`Simulation::run_until_true`](crate::engine::Simulation::run_until_true)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sought {
    /// The condition has just come true.
    Found,
    /// It did not until the end time.
    End,
    /// The steps ran out: call again.
    More,
}

/// What happened to a transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// A firing started: the input tokens were taken.
    Start,
    /// A firing ended: the output tokens were put.
    End,
    /// A firing was interrupted by a hold arc: the input tokens went back.
    Interrupt,
}

/// One step of the run, for a trace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    pub time: f64,
    pub transition: TransitionId,
    /// Which copy of the transition it was, from 1, if there are several.
    pub copy: Option<u32>,
    pub kind: EventKind,
    /// The kind of the tokens it fires with (0: plain, then the colours of the net), if it takes
    /// tokens of any colour.
    pub kind_of_tokens: Option<usize>,
}
