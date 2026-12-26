//! The reachability tree of the net, over the whole window.

mod drawing;

#[cfg(test)]
mod tests;

use crate::app::App;
use crate::canvas::{Palette, Transform, View};
use crate::i18n::{tr, trf};
use crate::tools_ui::{action_button, check, floating, paint_reset, paint_zoom};
use drawing::{BADGE, Drawn};
use eframe::egui;
use eframe::egui::{Align2, Key, Modifiers, Sense, Vec2};
use petri_core::{ArcKindRegistry, Net, PlaceId, TransitionId};
use petri_sim::{After, OMEGA, ReachabilityTree, SimError};
use std::collections::HashSet;

/// The tree opens with as many whole levels as have about this many nodes together.
const FIRST_NODES: usize = 100;

/// A marking is written as (1, 0, 2) for up to so many places; for more, the ones with tokens
/// are named.
const VECTOR_PLACES: usize = 12;

/// So many places are named in a box; the rest shows under the pointer.
const NAMED_PLACES: usize = 5;

/// The tree on the screen.
#[derive(Debug)]
pub(crate) struct TreeScreen {
    /// The net it is of.
    net: Net,
    tree: ReachabilityTree,
    priorities: bool,
    /// Nodes whose children are there but not shown.
    folded: HashSet<usize>,
    view: View,
    /// The view is still to be chosen: the root at the top, in the middle.
    fresh: bool,
    /// The nodes shown, a parent before its children; empty when they are to be laid out again.
    drawn: Vec<Drawn>,
    /// Places in the order a marking lists them, with the names they are called by.
    places: Vec<(PlaceId, String)>,
    transitions: Vec<String>,
    /// The number of each node's marking (a repeated one has that of the first).
    numbers: Vec<usize>,
}

/// The short names if they differ, otherwise the ones with the objects around.
pub(crate) fn names(short: Vec<String>, full: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let differ = short.iter().all(|n| !n.is_empty() && seen.insert(n));
    if differ { short } else { full }
}

fn id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

fn tokens(n: u64) -> String {
    if n == OMEGA {
        "ω".to_owned()
    } else {
        n.to_string()
    }
}

/// The tokens of a place: for one in many copies their sum and, where a copy has more than one,
/// what the copies have.
fn amount(copies: &[u64]) -> String {
    if let [n] = copies {
        return tokens(*n);
    }
    let sum = if copies.contains(&OMEGA) {
        OMEGA
    } else {
        copies.iter().fold(0_u64, |a, &b| a.saturating_add(b))
    };
    if copies.iter().all(|&n| n <= 1) {
        return tokens(sum);
    }
    let mut sorted: Vec<u64> = copies.iter().copied().filter(|&n| n > 0).collect();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    let parts: Vec<String> = sorted
        .chunk_by(|a, b| a == b)
        .map(|same| match same.len() {
            1 => tokens(same[0]),
            n => format!("{n}×{}", tokens(same[0])),
        })
        .collect();
    format!("{} [{}]", tokens(sum), parts.join(" + "))
}

impl TreeScreen {
    pub(crate) fn new(
        net: &Net,
        registry: &ArcKindRegistry,
        priorities: bool,
    ) -> Result<Self, SimError> {
        let mut tree = ReachabilityTree::new(net, registry, priorities)?;
        tree.open_levels(FIRST_NODES, registry)?;
        let places: Vec<PlaceId> = (0..net.places.len())
            .filter(|&i| net.places[i].reference.is_none())
            .map(|i| PlaceId(id(i)))
            .collect();
        let place_names = names(
            (places.iter().map(|&p| net.place_name(p).to_owned())).collect(),
            (places.iter().map(|&p| net.qualified_place_name(p))).collect(),
        );
        let transitions = names(
            net.transitions.iter().map(|t| t.name.clone()).collect(),
            (0..net.transitions.len())
                .map(|i| net.qualified_transition_name(TransitionId(id(i))))
                .collect(),
        );
        Ok(Self {
            net: net.clone(),
            tree,
            priorities,
            folded: HashSet::new(),
            view: View::default(),
            fresh: true,
            drawn: Vec::new(),
            places: places.into_iter().zip(place_names).collect(),
            transitions,
            numbers: Vec::new(),
        })
    }

    /// The marking of `node`, short.
    fn marking(&self, node: usize) -> String {
        let of = |place: PlaceId| {
            let all = amount(self.tree.tokens(node, place));
            // Which colours, if there are any.
            let kinds: Vec<String> = (0..=self.net.colours.len())
                .filter_map(|kind| {
                    let tokens = self.tree.tokens_of(node, place, kind)?;
                    let name = crate::token_colours::kind_name(&self.net.colours, kind);
                    (tokens.iter().any(|&n| n > 0)).then(|| format!("{} {name}", amount(tokens)))
                })
                .collect();
            match &kinds[..] {
                [] => all,
                kinds => kinds.join(" + "),
            }
        };
        if self.places.len() <= VECTOR_PLACES {
            let all: Vec<String> = self.places.iter().map(|&(p, _)| of(p)).collect();
            return format!("({})", all.join(", "));
        }
        let held: Vec<&(PlaceId, String)> = (self.places.iter())
            .filter(|(p, _)| self.tree.tokens(node, *p).iter().any(|&n| n > 0))
            .collect();
        let named = (held.iter().take(NAMED_PLACES)).map(|(p, name)| format!("{name}: {}", of(*p)));
        let mut text = named.collect::<Vec<_>>().join(", ");
        if held.len() > NAMED_PLACES {
            text.push_str(", …");
        }
        if text.is_empty() {
            "0".to_owned()
        } else {
            text
        }
    }

    fn number(&mut self) {
        let mut next = self.numbers.iter().max().map_or(0, |n| n + 1);
        for node in self.numbers.len()..self.tree.nodes().len() {
            if let After::Again(first) = self.tree.nodes()[node].after {
                self.numbers.push(self.numbers[first]);
            } else {
                self.numbers.push(next);
                next += 1;
            }
        }
    }

    fn children(&self, node: usize) -> &[usize] {
        if self.folded.contains(&node) {
            &[]
        } else {
            &self.tree.nodes()[node].children
        }
    }

    /// Whether a click on `node` shows more: `Some(true)`, or less: `Some(false)`.
    fn opens(&self, node: usize) -> Option<bool> {
        match self.tree.nodes()[node].after {
            After::More => Some(true),
            After::Children => Some(self.folded.contains(&node)),
            After::Dead | After::Again(_) => None,
        }
    }

    /// What is known of the net from the tree so far.
    fn summary(&self) -> String {
        let nodes = self.tree.nodes();
        let states = self.numbers.iter().max().map_or(0, |n| n + 1);
        let dead = nodes.iter().filter(|n| n.after == After::Dead).count();
        let mut parts = vec![trf!("states: {states}", states)];
        parts.push(trf!("dead ends: {dead}", dead));
        if !self.tree.is_whole() {
            return trf!("So far: {parts}", parts = parts.join(", "));
        }
        let mut most = 0;
        let mut unbounded = Vec::new();
        for (place, name) in &self.places {
            let all = (0..nodes.len()).flat_map(|n| self.tree.tokens(n, *place));
            match all.copied().max().unwrap_or(0) {
                OMEGA => unbounded.push(name.as_str()),
                n => most = most.max(n),
            }
        }
        parts.push(if unbounded.is_empty() {
            trf!("at most {most} in a place", most)
        } else {
            trf!("unbounded: {places}", places = unbounded.join(", "))
        });
        let fired: HashSet<u32> = nodes.iter().filter_map(|n| n.by).map(|b| b.0.0).collect();
        let never: Vec<&str> = (self.transitions.iter().enumerate())
            .filter(|&(i, _)| !fired.contains(&id(i)))
            .map(|(_, name)| name.as_str())
            .collect();
        if !never.is_empty() {
            parts.push(trf!("never fire: {names}", names = never.join(", ")));
        }
        trf!("The whole tree: {parts}", parts = parts.join(", "))
    }

    /// Everything about a node, under the pointer.
    fn details(&self, ui: &mut egui::Ui, node: usize) {
        let state = &self.tree.nodes()[node];
        ui.strong(format!("M{}", self.numbers[node]));
        for (place, name) in self.places.iter().take(40) {
            let copies = self.tree.tokens(node, *place);
            if self.places.len() <= VECTOR_PLACES || copies.iter().any(|&n| n > 0) {
                ui.label(format!("{name}: {}", amount(copies)));
            }
        }
        if let Some((t, copies)) = state.by {
            let name = &self.transitions[t.0 as usize];
            ui.separator();
            ui.label(if copies > 1 {
                trf!("After {name}, in any of {copies} copies", name, copies)
            } else {
                trf!("After {name}", name)
            });
        }
        ui.weak(match state.after {
            After::More => tr("Click: show the states after it"),
            After::Children if self.folded.contains(&node) => tr("Click: show the states after it"),
            After::Children => tr("Click: fold what is after it"),
            After::Dead => tr("A dead end: nothing can fire"),
            After::Again(_) => tr("Seen before. Click: go to where it is first"),
        });
    }
}

impl App {
    /// Shows the reachability tree of the net on the canvas, in place of everything else.
    pub(crate) fn open_tree(&mut self, priorities: bool) {
        self.sim.stop();
        match TreeScreen::new(&self.net, &self.registry, priorities) {
            Ok(tree) => {
                self.status = None;
                self.tree = Some(tree);
            }
            Err(e) => {
                self.tree = None;
                self.error(trf!(
                    "No reachability tree: {e}",
                    e = crate::i18n::problem(&e)
                ));
            }
        }
    }

    pub(crate) fn tree_screen(&mut self, ui: &mut egui::Ui) {
        // An AI assistant may have changed the net meanwhile.
        if let Some(priorities) = (self.tree.as_ref())
            .filter(|t| t.net != self.net)
            .map(|t| t.priorities)
        {
            self.open_tree(priorities);
        }
        let asks = self.asks() || ui.ctx().egui_wants_keyboard_input();
        let Some(screen) = &mut self.tree else {
            return;
        };
        let mut close = false;
        let mut priorities = screen.priorities;
        egui::Panel::top("tree-bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                close = action_button(ui, true, true, tr("Back to the net"), paint_reset)
                    .on_hover_text("Esc")
                    .clicked();
                ui.strong(tr("Reachability tree"));
                ui.separator();
                check(ui, &mut priorities, tr("With priorities")).on_hover_text(tr(
                    "On: where transitions compete for tokens, only the ones with the highest \
                     priority fire. Off: every enabled one may fire. Delays, channels and \
                     probabilities do not count",
                ));
                ui.separator();
                ui.label(screen.summary());
            });
            if screen.places.len() <= VECTOR_PLACES {
                let names: Vec<&str> = screen.places.iter().map(|(_, n)| n.as_str()).collect();
                ui.weak(format!("M = ({})", names.join(", ")));
            }
            // Those that differ are not taken together.
            let alike = |i: usize| {
                let o = petri_core::ObjectId(u32::try_from(i).unwrap_or(u32::MAX));
                screen.net.objects[i].count > 1 && !screen.net.copies_differ(o)
            };
            if (0..screen.net.objects.len()).any(alike) {
                ui.weak(tr(
                    "Copies of an object ×N are alike: only how many are in a state counts, not \
                     which. Their tokens are given together",
                ));
            }
            if !screen.tree.finds_unbounded() && !screen.tree.is_whole() {
                ui.weak(tr(
                    "With inhibitor arcs or priorities a place without bounds cannot be told \
                     (ω), so the tree may have no end",
                ));
            }
        });
        egui::Panel::bottom("tree-hint").show(ui, |ui| {
            ui.weak(tr(
                "Click a state with a plus to see the states after it, again to fold them. A dashed \
                 one was seen before: a click goes there. Red: a dead end. Ctrl+scroll zooms, F \
                 fits, Esc closes.",
            ));
        });
        let mut failed = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let size = ui.available_size();
                let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
                let rect = response.rect;
                let palette = Palette::new(ui.visuals());
                painter.rect_filled(rect, 0.0, palette.background);
                if screen.drawn.is_empty() {
                    screen.lay_out(&painter);
                }
                if std::mem::take(&mut screen.fresh) {
                    screen.start_view(rect);
                }
                if response.dragged() {
                    screen.view.pan += response.drag_delta();
                }
                screen.view.zoom_and_scroll(ui, &response);
                let key = |k| !asks && ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
                if key(Key::F) {
                    screen.fit(rect);
                }
                close |= key(Key::Escape);
                let tf = Transform {
                    origin: rect.min,
                    view: screen.view,
                };
                let hovered = response
                    .hover_pos()
                    .map(|p| tf.to_diagram(p))
                    .and_then(|p| {
                        // The plus hangs under the box.
                        let mut hit = screen.drawn.iter().filter(|d| {
                            d.rect.contains(p)
                                || (d.rect.center_bottom() + Vec2::new(0.0, BADGE)).distance(p)
                                    <= BADGE
                        });
                        hit.next().map(|d| d.node)
                    });
                if let Some(node) = hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        failed = screen.click(node, &painter, rect, &self.registry).err();
                    }
                }
                screen.draw(&painter, rect, &palette, hovered);
                if let Some(node) = hovered.filter(|_| !response.dragged()) {
                    response.on_hover_ui_at_pointer(|ui| screen.details(ui, node));
                }
                let zoom = format!("{:.0}%", screen.view.zoom * 100.0);
                if floating(ui, rect, Align2::RIGHT_BOTTOM, &zoom, paint_zoom)
                    .on_hover_text(tr("Fit the tree to the window (F)"))
                    .clicked()
                {
                    screen.fit(rect);
                    ui.ctx().request_repaint();
                }
            });
        if priorities != screen.priorities {
            self.open_tree(priorities);
        }
        if let Some(e) = failed {
            self.error(crate::i18n::problem(&e));
            close = true;
        }
        if close {
            self.tree = None;
            ui.ctx().request_repaint();
        }
    }
}
