//! Undo and redo by snapshots of the whole net.
//!
//! Edits are not recorded one by one: after each frame in which nothing is being dragged or
//! typed, the net is compared with the last committed snapshot, and a change becomes one undo
//! step. So a drag, or typing a name, is undone in one go.

use std::mem;

use petri_core::Net;

use crate::views::whichever_shown;

const LIMIT: usize = 200;

#[derive(Debug)]
pub(crate) struct History {
    undo: Vec<Net>,
    redo: Vec<Net>,
    committed: Net,
}

/// Whether `a` and `b` are the same net in different views.
fn only_view_differs(a: &Net, b: &Net) -> bool {
    a.view != b.view && whichever_shown(a) == whichever_shown(b)
}

impl History {
    pub(crate) fn new(net: &Net) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            committed: net.clone(),
        }
    }

    /// Records `net` as a new step if it differs from the last one. Showing another view is not a
    /// step: undone from there, a change goes in the view shown before it.
    pub(crate) fn commit(&mut self, net: &Net) {
        if *net == self.committed {
            return;
        }
        if only_view_differs(net, &self.committed) {
            self.committed = net.clone();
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
        if *before != self.committed && !only_view_differs(before, &self.committed) {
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
    fn showing_another_view_is_not_a_step() {
        use crate::diagram::{add_place, make_object};
        use petri_core::View;
        let mut net = Net::new("n");
        let p = add_place(&mut net, eframe::egui::Pos2::ZERO);
        make_object(&mut net, &[p]);
        for view in View::ALL {
            crate::views::show(&mut net, view);
        }
        crate::views::show(&mut net, View::Objects);
        let mut history = History::new(&net);
        net.places[0].name = "Queue".to_owned();
        history.commit(&net);
        for view in [View::Net, View::Folded, View::Objects] {
            crate::views::show(&mut net, view);
            history.commit(&net);
        }
        assert!(history.undo(&mut net));
        assert_ne!(net.places[0].name, "Queue");
        assert!(!history.can_undo(&net));
        // Nor does it take away what can be done again.
        crate::views::show(&mut net, View::Folded);
        history.commit(&net);
        assert!(history.redo(&mut net));
        assert_eq!(net.places[0].name, "Queue");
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
