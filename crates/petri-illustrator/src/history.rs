//! Undo and redo by snapshots of the whole net.
//!
//! Edits are not recorded one by one: after each frame in which nothing is being dragged or
//! typed, the net is compared with the last committed snapshot, and a change becomes one undo
//! step. So a drag, or typing a name, is undone in one go.

use std::mem;

use petri_core::Net;

const LIMIT: usize = 200;

#[derive(Debug)]
pub(crate) struct History {
    undo: Vec<Net>,
    redo: Vec<Net>,
    committed: Net,
}

impl History {
    pub(crate) fn new(net: &Net) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            committed: net.clone(),
        }
    }

    /// Records `net` as a new step if it differs from the last one.
    pub(crate) fn commit(&mut self, net: &Net) {
        if *net == self.committed {
            return;
        }
        self.undo
            .push(mem::replace(&mut self.committed, net.clone()));
        self.redo.clear();
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
    }

    pub(crate) fn undo(&mut self, net: &mut Net) -> bool {
        self.commit(net);
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.redo
            .push(mem::replace(&mut self.committed, previous.clone()));
        *net = previous;
        true
    }

    pub(crate) fn redo(&mut self, net: &mut Net) -> bool {
        self.commit(net);
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo
            .push(mem::replace(&mut self.committed, next.clone()));
        *net = next;
        true
    }

    /// Where the steps are now, to [`squash`](Self::squash) or [`roll_back`](Self::roll_back)
    /// to later.
    pub(crate) fn mark(&self) -> usize {
        self.undo.len()
    }

    /// Makes the steps since `mark` one step from `before` to `net`.
    pub(crate) fn squash(&mut self, mark: usize, before: &Net, net: &Net) {
        self.commit(net);
        self.undo.truncate(mark);
        if *before != self.committed {
            self.undo.push(before.clone());
        }
    }

    /// Forgets the steps since `mark`, going back to `before`.
    pub(crate) fn roll_back(&mut self, mark: usize, before: &Net) {
        self.undo.truncate(mark);
        self.committed = before.clone();
    }

    pub(crate) fn can_undo(&self, net: &Net) -> bool {
        !self.undo.is_empty() || *net != self.committed
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_steps() {
        let mut net = Net::new("n");
        let mut history = History::new(&net);
        assert!(!history.can_undo(&net));

        net.add_place("P1", 0);
        history.commit(&net);
        net.add_place("P2", 0);
        // Not committed yet: undo commits it first, then steps back over it.
        assert!(history.undo(&mut net));
        assert_eq!(net.places.len(), 1);
        assert!(history.undo(&mut net));
        assert!(net.places.is_empty());
        assert!(!history.undo(&mut net));

        assert!(history.redo(&mut net));
        assert!(history.redo(&mut net));
        assert_eq!(net.places.len(), 2);
        assert!(!history.can_redo());
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut net = Net::new("n");
        let mut history = History::new(&net);
        net.add_place("P1", 0);
        history.commit(&net);
        history.undo(&mut net);
        assert!(history.can_redo());

        net.add_transition("T1", 0);
        history.commit(&net);
        assert!(!history.can_redo());
    }
}
