//! A step back in a run. A run cannot be undone, but with the same seed it goes the same way: from
//! a state kept on the way it is run again, to one step before.

use petri_core::ArcKindRegistry;
use petri_sim::{SimError, Simulation};
use std::time::{Duration, Instant};

/// How many states are kept at most.
const MOST: usize = 14;
/// Between two states kept, at least so many steps and so much time: running that again is not
/// noticed.
const STEPS: u64 = 1000;
const TIME: Duration = Duration::from_millis(200);

/// A state of the run, with the trace up to it.
type State = (Simulation, Vec<String>);

/// States a run went through, the earliest first.
#[derive(Debug, Default)]
pub(super) struct Past {
    states: Vec<State>,
    kept: Option<Instant>,
}

impl Past {
    pub(super) fn clear(&mut self) {
        self.states.clear();
    }

    /// Keeps the state of `run` if it is far enough from the last one kept; the first always.
    pub(super) fn keep(&mut self, run: &Simulation, trace: &[String]) {
        let far = self.states.last().is_none_or(|(last, _)| {
            run.steps() >= last.steps() + STEPS && self.kept.is_none_or(|at| at.elapsed() >= TIME)
        });
        if far {
            self.push(run, trace);
        }
    }

    fn push(&mut self, run: &Simulation, trace: &[String]) {
        self.states.push((run.clone(), trace.to_vec()));
        self.kept = Some(Instant::now());
        if self.states.len() > MOST {
            // The one missed the least: the nearer to the end, the closer they stay.
            let now = run.steps();
            #[allow(clippy::cast_precision_loss)]
            let gap = |i: &usize| {
                let at = |i: usize| self.states[i].0.steps();
                (at(i + 1) - at(i - 1)) as f64 / (now - at(i - 1) + 1) as f64
            };
            let least = (1..self.states.len() - 1).min_by(|a, b| gap(a).total_cmp(&gap(b)));
            if let Some(i) = least {
                self.states.remove(i);
            }
        }
    }

    /// The state one step before that of `run`; if the clock has gone on since its last step, the
    /// state right after that. `gather` takes the events of a run into its trace.
    pub(super) fn before(
        &mut self,
        run: &Simulation,
        registry: &ArcKindRegistry,
        gather: impl Fn(&mut Simulation, &mut Vec<String>),
    ) -> Result<Option<State>, SimError> {
        let target = if run.waited() {
            run.steps()
        } else if let Some(target) = run.steps().checked_sub(1) {
            target
        } else {
            return Ok(None);
        };
        while (self.states.last())
            .is_some_and(|(s, _)| s.steps() > target || (s.steps() == target && s.waited()))
        {
            self.states.pop();
        }
        let Some((mut state, mut trace)) = self.states.last().cloned() else {
            return Ok(None);
        };
        // The next steps back start from states kept here, ever closer to this one.
        let middle = |at: u64| at + (target - at).div_ceil(2);
        let mut next = middle(state.steps());
        while state.steps() < target {
            if !state.step(registry)? {
                break;
            }
            if state.steps() == next && target - next > 16 {
                gather(&mut state, &mut trace);
                self.push(&state, &trace);
                next = middle(next);
            } else if state.steps().is_multiple_of(4096) {
                gather(&mut state, &mut trace);
            }
        }
        gather(&mut state, &mut trace);
        Ok(Some((state, trace)))
    }
}
