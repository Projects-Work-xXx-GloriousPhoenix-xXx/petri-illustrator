//! Work with runs on threads of its own, while the window goes on being drawn.

use super::search::{Failed, Progress};
use crate::i18n::{tr, trf};
use petri_core::ArcKindRegistry;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

/// How many threads to run on: all but one, which is left for the window.
pub(crate) fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).max(1))
}

/// Work that is going on. Dropped, it stops.
#[derive(Debug)]
pub(super) struct Job<T> {
    stop: Arc<AtomicBool>,
    progress: Arc<Progress>,
    outcome: mpsc::Receiver<Result<T, Failed>>,
}

impl<T: Send + 'static> Job<T> {
    pub(super) fn start(
        work: impl FnOnce(&ArcKindRegistry, &Progress, &(dyn Fn() -> bool + Sync)) -> Result<T, Failed>
        + Send
        + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Progress::default());
        let (give, outcome) = mpsc::channel();
        let job = Self {
            stop: Arc::clone(&stop),
            progress: Arc::clone(&progress),
            outcome,
        };
        std::thread::spawn(move || {
            let registry = ArcKindRegistry::with_builtins();
            let stopped = || stop.load(Ordering::Relaxed);
            let _ = give.send(work(&registry, &progress, &stopped));
        });
        job
    }

    pub(super) fn outcome(&self) -> Option<Result<T, Failed>> {
        match self.outcome.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Failed::Stopped)),
        }
    }
}

impl<T> Job<T> {
    /// The part of the runs that are over, of this look nearer, and which look it is.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn part(&self) -> (f32, usize) {
        let of = |n: &std::sync::atomic::AtomicUsize| n.load(Ordering::Relaxed);
        let part = of(&self.progress.done) as f32 / of(&self.progress.all).max(1) as f32;
        (part, of(&self.progress.round))
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// `a = 1, b = 2`.
pub(crate) fn named(names: &[String], at: &[f64]) -> String {
    let named: Vec<String> = (names.iter().zip(at))
        .map(|(name, value)| format!("{name} = {value}"))
        .collect();
    named.join(", ")
}

/// What went wrong, in words; nothing if the user stopped it.
pub(super) fn problem(names: &[String], failed: &Failed) -> Option<String> {
    let (at, reason) = match failed {
        Failed::Stopped => return None,
        Failed::Net(at, e) => (at, crate::i18n::problem(e)),
        Failed::Run(at, e) => (at, crate::i18n::problem(e)),
        Failed::TooLong(at) => (at, tr("the run takes too many steps").to_owned()),
    };
    Some(if at.is_empty() {
        reason
    } else {
        trf!("With {values}: {reason}", values = named(names, at), reason)
    })
}
