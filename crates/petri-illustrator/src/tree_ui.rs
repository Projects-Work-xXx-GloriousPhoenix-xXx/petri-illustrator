//! The reachability tree of the net, over the whole window.

use std::collections::HashSet;

use crate::i18n::{tr, trf};
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke, StrokeKind,
    Vec2,
};
use petri_core::{ArcKindRegistry, Net, PlaceId, TransitionId};
use petri_sim::{After, OMEGA, ReachabilityTree, SimError};

use crate::app::App;
use crate::canvas::{MIN_ZOOM, Palette, Transform, View};
use crate::tools_ui::{action_button, check, floating, paint_reset, paint_zoom};

/// The tree opens with as many whole levels as have about this many nodes together.
const FIRST_NODES: usize = 100;
/// A marking is written as (1, 0, 2) for up to so many places; for more, the ones with tokens
/// are named.
const VECTOR_PLACES: usize = 12;
/// So many places are named in a box; the rest shows under the pointer.
const NAMED_PLACES: usize = 5;
/// Sizes of the drawing.
const BOX_HEIGHT: f32 = 26.0;
const LABEL_HEIGHT: f32 = 18.0;
const LEVEL_HEIGHT: f32 = 110.0;
const GAP: f32 = 16.0;
const BADGE: f32 = 8.0;

/// A state as drawn.
#[derive(Debug, Clone)]
struct Drawn {
    node: usize,
    rect: Rect,
    text: String,
    /// The transition that led to it, above its box.
    by: String,
}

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
        let of = |place: PlaceId| amount(self.tree.tokens(node, place));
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

    /// Places the nodes: a level under a level, every node over the middle of its children.
    fn lay_out(&mut self, painter: &egui::Painter) {
        self.number();
        let width = |text: &str, size: f32| {
            let font = FontId::proportional(size);
            painter
                .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
                .size()
                .x
        };
        let count = self.tree.nodes().len();
        // The nodes shown, their boxes at the origin for now.
        let mut shown: Vec<usize> = vec![0];
        let mut next = 0;
        while let Some(&node) = shown.get(next) {
            shown.extend_from_slice(self.children(node));
            next += 1;
        }
        let mut drawn = Vec::with_capacity(shown.len());
        let mut wide = vec![0.0_f32; count];
        for &node in &shown {
            let state = &self.tree.nodes()[node];
            let same = matches!(state.after, After::Again(_));
            let sign = if same { "= " } else { "" };
            let text = format!("{sign}M{} {}", self.numbers[node], self.marking(node));
            let by = (state.by)
                .map_or_else(String::new, |(t, _)| self.transitions[t.0 as usize].clone());
            let size = Vec2::new(width(&text, 13.0) + 16.0, BOX_HEIGHT);
            wide[node] = size.x.max(width(&by, 12.0)) + GAP;
            drawn.push(Drawn {
                node,
                rect: Rect::from_min_size(Pos2::ZERO, size),
                text,
                by,
            });
        }
        // From the last level up: the children side by side, each branch as near to the ones
        // before it as no level of theirs forbids. `edges` holds, for each level of a branch, how
        // far it reaches left and right of its top node.
        let mut edges: Vec<Vec<(f32, f32)>> = vec![Vec::new(); count];
        let mut shift = vec![0.0_f32; count];
        for &node in shown.iter().rev() {
            let children = self.children(node);
            let mut all: Vec<(f32, f32)> = Vec::new();
            for &c in children {
                let branch = std::mem::take(&mut edges[c]);
                let x = (all.iter().zip(&branch))
                    .map(|(before, own)| before.1 - own.0)
                    .fold(f32::NEG_INFINITY, f32::max);
                shift[c] = if x.is_finite() { x } else { 0.0 };
                for (level, own) in branch.iter().enumerate() {
                    let (left, right) = (own.0 + shift[c], own.1 + shift[c]);
                    match all.get_mut(level) {
                        Some(edge) => *edge = (edge.0.min(left), edge.1.max(right)),
                        None => all.push((left, right)),
                    }
                }
            }
            // The node over the middle between its first and last child.
            let middle = match children {
                [first, .., last] => f32::midpoint(shift[*first], shift[*last]),
                _ => 0.0,
            };
            for &c in children {
                shift[c] -= middle;
            }
            let half = wide[node] / 2.0;
            let below = all.into_iter().map(|(l, r)| (l - middle, r - middle));
            edges[node] = std::iter::once((-half, half)).chain(below).collect();
        }
        // Down again, from shifts to places.
        let mut x = vec![0.0_f32; count];
        for d in &mut drawn {
            let state = &self.tree.nodes()[d.node];
            x[d.node] = shift[d.node] + state.parent.map_or(0.0, |p| x[p]);
            #[allow(clippy::cast_precision_loss)]
            let y = state.level as f32 * LEVEL_HEIGHT;
            d.rect = Rect::from_center_size(Pos2::new(x[d.node], y), d.rect.size());
        }
        self.drawn = drawn;
    }

    fn drawn(&self, node: usize) -> Option<&Drawn> {
        self.drawn.iter().find(|d| d.node == node)
    }

    fn bounds(&self) -> Rect {
        let all = |r: Rect, d: &Drawn| r.union(d.rect);
        self.drawn.iter().fold(Rect::NOTHING, all).expand(30.0)
    }

    fn fit(&mut self, rect: Rect) {
        let bounds = self.bounds();
        let zoom = (rect.width() / bounds.width()).min(rect.height() / bounds.height());
        self.view.zoom = zoom.clamp(MIN_ZOOM, 1.5);
        self.view.pan = rect.size() / 2.0 - bounds.center().to_vec2() * self.view.zoom;
    }

    /// At first the root is at the top; a big tree goes out of the window rather than being too
    /// small to read.
    fn start_view(&mut self, rect: Rect) {
        self.fit(rect);
        self.view.zoom = self.view.zoom.clamp(0.7, 1.2);
        self.view.pan = Vec2::new(rect.width() / 2.0, 50.0);
    }

    /// Opens or folds `node`; a repeated marking leads to its first. What was clicked stays where
    /// it is on the screen.
    fn click(
        &mut self,
        node: usize,
        painter: &egui::Painter,
        rect: Rect,
        registry: &ArcKindRegistry,
    ) -> Result<(), SimError> {
        let before = self.drawn(node).map(|d| d.rect.center());
        let mut stays = node;
        match self.tree.nodes()[node].after {
            After::More => self.tree.open(node, registry)?,
            After::Children => {
                if !self.folded.remove(&node) {
                    self.folded.insert(node);
                }
            }
            After::Again(first) => {
                stays = first;
                let mut at = self.tree.nodes()[first].parent;
                while let Some(parent) = at {
                    self.folded.remove(&parent);
                    at = self.tree.nodes()[parent].parent;
                }
            }
            After::Dead => return Ok(()),
        }
        self.lay_out(painter);
        if let (Some(before), Some(after)) = (before, self.drawn(stays).map(|d| d.rect.center())) {
            if stays == node {
                self.view.pan -= (after - before) * self.view.zoom;
            } else {
                self.view.pan = rect.size() / 2.0 - after.to_vec2() * self.view.zoom;
            }
        }
        Ok(())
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

    fn draw(&self, painter: &egui::Painter, rect: Rect, palette: &Palette, hovered: Option<usize>) {
        let tf = Transform {
            origin: rect.min,
            view: self.view,
        };
        let red = painter.ctx().global_style().visuals.error_fg_color;
        let zoom = self.view.zoom;
        let texts = zoom > 0.25;
        let mut at = vec![Pos2::ZERO; self.tree.nodes().len()];
        let first = hovered.map(|h| match self.tree.nodes()[h].after {
            After::Again(first) => first,
            _ => h,
        });
        for d in &self.drawn {
            let state = &self.tree.nodes()[d.node];
            let shape = Rect::from_min_max(tf.to_screen(d.rect.min), tf.to_screen(d.rect.max));
            at[d.node] = shape.center_bottom();
            if let Some(parent) = state.parent {
                let from = at[parent];
                let to = shape.center_top() - Vec2::new(0.0, tf.scale(LABEL_HEIGHT));
                if rect.intersects(Rect::from_two_pos(from, to).expand(2.0)) {
                    painter.line_segment([from, to], Stroke::new(1.0, palette.weak));
                }
            }
            if !rect.intersects(shape.expand(tf.scale(LABEL_HEIGHT + BADGE))) {
                continue;
            }
            let again = matches!(state.after, After::Again(_));
            let dead = state.after == After::Dead;
            let ink = if again { palette.weak } else { palette.ink };
            let line = match first {
                Some(f) if f == d.node || hovered == Some(d.node) => {
                    Stroke::new(2.0, palette.accent)
                }
                _ if dead => Stroke::new(2.0, red),
                _ => Stroke::new(1.0, ink),
            };
            painter.rect_filled(shape, tf.scale(6.0), palette.node_fill);
            if again {
                let [a, b, c, e] = [
                    shape.left_top(),
                    shape.right_top(),
                    shape.right_bottom(),
                    shape.left_bottom(),
                ];
                let (dash, gap) = (tf.scale(5.0).max(1.0), tf.scale(4.0).max(1.0));
                painter.extend(Shape::dashed_line(&[a, b, c, e, a], line, dash, gap));
            } else {
                painter.rect_stroke(shape, tf.scale(6.0), line, StrokeKind::Middle);
            }
            if texts {
                let big = FontId::proportional(tf.scale(13.0));
                painter.text(shape.center(), Align2::CENTER_CENTER, &d.text, big, ink);
                let above = shape.center_top() - Vec2::new(0.0, tf.scale(3.0));
                let small = FontId::proportional(tf.scale(12.0));
                painter.text(above, Align2::CENTER_BOTTOM, &d.by, small, palette.weak);
            }
            // A plus where there is more; a minus only under the pointer, to keep the rest calm.
            let opens = self.opens(d.node);
            if opens == Some(true) || (opens.is_some() && hovered == Some(d.node)) {
                let radius = tf.scale(BADGE);
                let middle = shape.center_bottom() + Vec2::new(0.0, radius);
                painter.circle(
                    middle,
                    radius,
                    palette.accent,
                    Stroke::new(1.0, palette.node_fill),
                );
                let bar = Stroke::new(tf.scale(1.6), palette.node_fill);
                painter.hline(
                    middle.x - radius * 0.5..=middle.x + radius * 0.5,
                    middle.y,
                    bar,
                );
                if opens == Some(true) {
                    painter.vline(
                        middle.x,
                        middle.y - radius * 0.5..=middle.y + radius * 0.5,
                        bar,
                    );
                }
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn show(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.tree_screen(ui));
        output.textures_delta.clear();
    }

    /// Two tokens that go one by one from `P` to `Q`, where they stay, and a source beside.
    fn net() -> Net {
        let mut net = Net::new("n");
        let (p, q) = (net.add_place("P", 2), net.add_place("Q", 0));
        let go = net.add_transition("go", 0);
        net.add_input(p, go, 1, "standard");
        net.add_output(go, q, 1);
        net
    }

    fn click_on(screen: &mut TreeScreen, ctx: &egui::Context, node: usize) {
        let painter = ctx.debug_painter();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
        let registry = ArcKindRegistry::with_builtins();
        screen.click(node, &painter, rect, &registry).unwrap();
    }

    #[test]
    fn the_tree_takes_the_window_until_escape() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.net = net();
        app.open_tree(false);
        show(&mut app, &ctx, Vec::new());
        let screen = app.tree.as_ref().unwrap();
        let texts: Vec<&str> = screen.drawn.iter().map(|d| d.text.as_str()).collect();
        assert_eq!(texts, ["M0 (2, 0)", "M1 (1, 1)", "M2 (0, 2)"]);
        assert!(screen.summary().contains("states: 3, dead ends: 1"));

        // Another net: another tree.
        app.net.places[0].initial_tokens = 1;
        show(&mut app, &ctx, Vec::new());
        assert_eq!(app.tree.as_ref().unwrap().drawn.len(), 2);

        let escape = egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        show(&mut app, &ctx, vec![escape]);
        assert!(app.tree.is_none());
    }

    #[test]
    fn a_click_folds_opens_and_goes_to_the_first() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.net = net();
        // A token may come back, too.
        let back = app.net.add_transition("back", 0);
        app.net.add_input(PlaceId(1), back, 1, "standard");
        app.net.add_output(back, PlaceId(0), 1);
        app.open_tree(false);
        show(&mut app, &ctx, Vec::new());
        let screen = app.tree.as_mut().unwrap();
        let all = screen.drawn.len();
        let on_screen = |s: &TreeScreen, node| {
            s.view.pan + s.drawn(node).unwrap().rect.center().to_vec2() * s.view.zoom
        };
        let before = on_screen(screen, 1);
        click_on(screen, &ctx, 1);
        assert_eq!(screen.opens(1), Some(true));
        assert!(screen.drawn.len() < all);
        assert!((on_screen(screen, 1) - before).length() < 0.01);
        click_on(screen, &ctx, 1);
        assert_eq!(screen.drawn.len(), all);
        let again = (screen.drawn.iter()).find(|d| d.text.starts_with("= M0"));
        let again = again.unwrap().node;
        click_on(screen, &ctx, again);
        assert_eq!(on_screen(screen, 0), Vec2::new(600.0, 400.0));
        // No two boxes of a level overlap.
        for a in &screen.drawn {
            for b in &screen.drawn {
                assert!(a.node == b.node || !a.rect.intersects(b.rect));
            }
        }
    }

    #[test]
    fn tokens_of_copies_are_given_together() {
        assert_eq!(amount(&[3]), "3");
        assert_eq!(amount(&[1, 1, 0]), "2");
        assert_eq!(amount(&[2, 1, 1]), "4 [2 + 2×1]");
        assert_eq!(amount(&[2, 2, 0]), "4 [2×2]");
        assert_eq!(amount(&[3, 0]), "3 [3]");
        assert_eq!(amount(&[OMEGA, 0]), "ω [ω]");
    }
}
