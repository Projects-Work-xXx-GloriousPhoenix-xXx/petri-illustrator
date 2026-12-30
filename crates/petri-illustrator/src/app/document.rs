//! The document of the window: the net or a template shown, undo, consistency.

use super::{App, Mode};
use crate::diagram::{Node, Selection};
use crate::history::History;
use crate::i18n::tr;
use petri_core::Net;
use std::path::PathBuf;

impl App {
    /// Whether the net has unsaved changes. Which of its views is shown is not one, nor what is
    /// measured in it: that is kept with the net when it is saved, but the model is the same.
    pub(super) fn dirty(&self) -> bool {
        let document = self.document();
        if document == self.saved {
            return false;
        }
        // Asked every frame.
        if let Some((known, changed)) = &*self.changed.borrow()
            && *known == document
        {
            return *changed;
        }
        let whole = |net: &Net| {
            let mut whole = crate::views::whichever_shown(net);
            whole.token_times.clear();
            whole
        };
        let changed = whole(&document) != whole(&self.saved);
        self.changed.replace(Some((document, changed)));
        changed
    }

    /// The whole net, with the template shown on the canvas, if one is, in its place.
    pub(crate) fn document(&self) -> Net {
        match (&self.stash, self.tab) {
            (Some(net), Some(i)) => {
                let mut document = net.clone();
                if let Some(template) = document.templates.get_mut(i) {
                    template.net = self.net.clone();
                }
                document
            }
            _ => self.model_of_copies().unwrap_or_else(|| self.net.clone()),
        }
    }

    /// Replaces the whole net, showing the same tab if it is still there.
    pub(crate) fn set_document(&mut self, document: Net) {
        match self.tab {
            Some(i) if i < document.templates.len() => {
                self.net = document.templates[i].net.clone();
                self.stash = Some(document);
                self.copies_from = None;
                self.synced = self.net.clone();
            }
            _ => {
                if self.tab.take().is_some()
                    && let Some(view) = self.net_view.take()
                {
                    self.view = view;
                }
                self.stash = None;
                self.net = document;
                self.draw_copies();
            }
        }
    }

    /// Shows template `tab` on the canvas, or the net for `None`.
    pub(crate) fn open_tab(&mut self, tab: Option<usize>) {
        if tab == self.tab {
            return;
        }
        let mut document = self.document();
        if tab.is_some_and(|i| i >= document.templates.len()) {
            return;
        }
        self.selection.clear();
        self.moving.clear();
        self.drag = None;
        self.arc_from = None;
        match (self.tab, tab) {
            (None, Some(_)) => {
                self.net_view = Some(self.view);
                // Templates belong with the objects: back from one is to that view.
                let objects = petri_core::View::Objects;
                if document.view != objects && document.has_view(objects) {
                    crate::views::show(&mut document, objects);
                    self.net_view = None;
                }
                self.before_template = Some(document.clone());
                self.fit_requested = true;
            }
            (Some(_), None) => {
                if let Some(before) = self.before_template.take()
                    && before != document
                {
                    crate::views::make_room(&mut document, &before);
                }
                match self.net_view.take() {
                    Some(view) => self.view = view,
                    None => self.fit_requested = true,
                }
            }
            _ => self.fit_requested = true,
        }
        self.tab = tab;
        self.set_document(document);
    }

    /// Changes the whole net with `change`.
    pub(crate) fn change_document(&mut self, change: impl FnOnce(&mut Net)) {
        let mut document = self.document();
        change(&mut document);
        self.set_document(document);
    }

    /// Opens `net` of `file` as not saved.
    pub(crate) fn load_unsaved(&mut self, net: Net, file: Option<PathBuf>) {
        self.load(net, file);
        self.saved = Net::default();
        self.changed.take();
    }

    /// How many documents were opened or begun.
    pub(crate) fn loaded(&self) -> u64 {
        self.loaded
    }

    pub(crate) fn saved_document(&self) -> &Net {
        &self.saved
    }

    /// Takes `document` in as another window has it, its file and what is saved there.
    pub(crate) fn stand_in(&mut self, document: Net, saved: Net, file: Option<PathBuf>) {
        self.set_document(document);
        self.history = History::new(&self.document());
        self.saved = saved;
        self.path = file;
    }

    /// Starts `net` as a new, unsaved net.
    pub(crate) fn load_new(&mut self, net: Net) {
        self.load(net, None);
    }

    pub(super) fn load(&mut self, mut net: Net, path: Option<PathBuf>) {
        self.loaded += 1;
        crate::templates::adopt_linked_copies(&mut net);
        crate::templates::derive_all(&mut net);
        if !net.objects.is_empty() {
            crate::views::mend_folded(&mut net);
        }
        crate::views::settle_views(&mut net);
        crate::templates::derive_all(&mut net);
        self.new_document = None;
        self.repeats = None;
        self.series = crate::series_ui::SeriesWindow::default();
        self.distribution = None;
        self.colours_on = false;
        self.colours_off_asked = false;
        self.history = History::new(&net);
        self.synced = net.clone();
        self.tab = None;
        self.stash = None;
        self.net_view = None;
        self.before_template = None;
        self.saved = net.clone();
        self.changed.take();
        self.net = net;
        self.mode = Mode::Edit;
        self.draw_copies();
        self.marking = petri_sim::initial_marking(&self.net, &self.registry);
        self.path = path;
        self.selection.clear();
        self.drag = None;
        self.arc_from = None;
        self.sim.reset();
        self.fit_requested = true;
        self.look_for_runs();
    }

    /// The document the program starts with: an empty net, with the question what to start over
    /// it if `ask`.
    pub(crate) fn start(&mut self, ask: bool) {
        let empty = crate::new_ui::document(tr("Untitled"), crate::new_ui::Kind::Net);
        self.load(empty, None);
        self.fit_requested = false;
        if ask {
            self.ask_new();
        }
    }

    pub(crate) fn undo(&mut self) {
        self.step_history(false);
    }

    pub(super) fn redo(&mut self) {
        self.step_history(true);
    }

    /// Undoes (or redoes) one step; whether there was one.
    pub(crate) fn step_history(&mut self, redo: bool) -> bool {
        let mut document = self.document();
        let done = self.mode == Mode::Edit
            && if redo {
                self.history.redo(&mut document)
            } else {
                self.history.undo(&mut document)
            };
        if done {
            self.set_document(document);
            self.drag = None;
        }
        done
    }

    /// Makes the current net one undo step of its own (before and after a change from outside).
    /// The names of the parameters fields may be bound to: the net's, or while a template is
    /// edited, those of the net it belongs to.
    pub(super) fn symbol_names(&self) -> Vec<String> {
        let net = match (&self.tab, &self.stash) {
            (Some(_), Some(document)) => document,
            _ => &self.net,
        };
        net.symbols.iter().map(|s| s.name.clone()).collect()
    }

    /// Where the undo steps are now (after committing what is pending).
    pub(crate) fn history_mark(&mut self) -> usize {
        self.commit_history();
        self.history.mark()
    }

    /// Makes the steps since `mark` one undo step from `before`.
    pub(crate) fn squash_history(&mut self, mark: usize, before: &Net) {
        let document = self.document();
        self.history.squash(mark, before, &document);
    }

    /// Puts `before` back and forgets the steps since `mark`.
    pub(crate) fn roll_back(&mut self, mark: usize, before: Net) {
        self.history.roll_back(mark, &before);
        self.selection.clear();
        self.set_document(before);
    }

    pub(crate) fn commit_history(&mut self) {
        let document = self.document();
        self.history.commit(&document);
    }

    /// Keeps instances what their templates say: after an edit of a template, its instances
    /// follow; an edit of an instance itself is undone. Keeps the selection.
    pub(super) fn keep_consistent(&mut self) {
        if self.net == self.synced {
            return;
        }
        let expected = std::mem::take(&mut self.expected);
        if self.copies_drawn() {
            self.keep_copies();
            return;
        }
        self.net.tidy_crossings();
        if let Some(i) = self.tab {
            if let Some(document) = self.stash.as_mut()
                && let Some(template) = document.templates.get_mut(i)
            {
                template.net = self.net.clone();
                crate::templates::tidy_template(template);
                crate::templates::derive_all(document);
                // Instances inside the template follow their own templates.
                self.net = document.templates[i].net.clone();
                let net = &self.net;
                self.selection.retain(|s| s.exists(net));
            }
            self.synced = self.net.clone();
            return;
        }
        crate::views::follow_references(&mut self.net);
        // A node of an instance dragged apart from the rest moves in its template.
        let adopted = crate::templates::adopt_moves(&mut self.net, &self.synced);
        let bent = crate::templates::adopt_arcs(&mut self.net, &self.synced);
        let expected = expected || adopted || bent;
        let before = self.net.clone();
        let arcs: Vec<_> = self
            .selection
            .iter()
            .filter_map(|s| match *s {
                Selection::Arc(i) => crate::templates::arc_key(&self.net, i),
                _ => None,
            })
            .collect();
        let removed = crate::templates::derive_all(&mut self.net);
        if self.net != before {
            let net = &self.net;
            let mut selection: Vec<Selection> = self
                .selection
                .iter()
                .filter_map(|s| match *s {
                    Selection::Node(n) => removed.remap(n).map(Selection::Node),
                    Selection::Object(o) => removed.remap_object(o).map(Selection::Object),
                    Selection::Link(p) => match removed.remap(Node::Place(p))? {
                        Node::Place(p) => Some(Selection::Link(p)),
                        Node::Transition(_) => None,
                    },
                    Selection::Arc(_) => None,
                })
                .collect();
            selection.extend(arcs.iter().filter_map(|key| {
                (0..net.arcs.len())
                    .find(|&i| crate::templates::arc_key(net, i).as_ref() == Some(key))
                    .map(Selection::Arc)
            }));
            self.selection = selection;
            self.moving.clear();
            self.drag = None;
            if !expected {
                self.info(tr(
                    "Nodes and arcs of a template instance come from its template: open the \
                     template (Templates, on the left) to change them, or Unlink the instance.",
                ));
            }
        }
        self.synced = self.net.clone();
    }
}
