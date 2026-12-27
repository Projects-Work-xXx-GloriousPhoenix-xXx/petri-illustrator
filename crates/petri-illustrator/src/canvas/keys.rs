//! The canvas under the keyboard: shortcuts, the wheel of arc kinds, the context menu, the clipboard.

use super::{GRID, SNAP};
use crate::app::{App, Mode, Tool};
use crate::i18n::{tr, trf};
use crate::{diagram, geometry};
use eframe::egui;
use eframe::egui::{Key, Modifiers, Pos2, Rect, Vec2};

impl App {
    /// While `A` is held: after a moment the wheel of arc kinds round the pointer; on release, the
    /// kind under the pointer for the next arcs (none in the middle keeps the current one).
    pub(super) fn arc_wheel(&mut self, ui: &egui::Ui) {
        let Some(wheel) = self.wheel else {
            return;
        };
        let typing = ui.ctx().egui_wants_keyboard_input();
        if self.mode != Mode::Edit || typing {
            self.wheel = None;
            return;
        }
        let (held, now, pointer) =
            ui.input(|i| (i.key_down(Key::A), i.time, i.pointer.hover_pos()));
        let kinds: Vec<&'static str> = self.registry.ids().collect();
        let hovered = pointer.and_then(|p| crate::arc_wheel::pick(wheel.center, p, kinds.len()));
        if held {
            if wheel.shown(now) {
                let painter = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("arc-wheel"),
                ));
                crate::arc_wheel::draw(
                    &painter,
                    ui.visuals(),
                    wheel.center,
                    &kinds,
                    self.arc_kind,
                    hovered,
                );
                ui.ctx().request_repaint();
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(wheel.left(now)));
            }
            return;
        }
        self.wheel = None;
        if wheel.shown(now)
            && let Some(kind) = hovered.and_then(|i| kinds.get(i))
        {
            self.arc_kind = kind;
            self.tool = Tool::Arc;
        }
    }

    pub(super) fn keyboard(&mut self, ui: &egui::Ui, rect: Rect, pointer: Option<Pos2>) {
        if ui.ctx().egui_wants_keyboard_input() || self.asks() {
            return;
        }
        let pressed = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if pressed(Key::Escape) && !(self.drag.is_none() && self.leave_bend()) {
            self.arc_from = None;
            self.wheel = None;
            self.drag = None;
            self.selection.clear();
            self.crossing = None;
            self.repeats = None;
        }
        if pressed(Key::F) {
            self.fit_to(rect);
        }
        if pressed(Key::H) {
            self.view.pan = rect.size() / 2.0;
        }
        if self.mode != Mode::Edit {
            return;
        }
        for tool in Tool::ALL {
            if pressed(tool.key()) {
                if tool != Tool::Select && self.refuses_drawing() {
                    continue;
                }
                self.tool = tool;
                self.arc_from = None;
                // Held, A brings up the wheel of arc kinds (its repeats keep the first press).
                if tool == Tool::Arc && self.wheel.is_none() {
                    let (at, now) = ui.input(|i| (i.pointer.hover_pos(), i.time));
                    self.wheel = Some(crate::arc_wheel::Wheel::new(at, rect, now));
                }
            }
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.delete_key();
        }
        if pressed(Key::R) {
            self.turn_or_reverse();
        }
        // Plus needs Shift on the main row: the key without it will do.
        if pressed(Key::Plus) || pressed(Key::Equals) {
            self.step_selection(true);
        }
        if pressed(Key::Minus) {
            self.step_selection(false);
        }
        let command = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if command(Key::A) {
            self.selection = diagram::select_all(&self.net);
        }
        if command(Key::D) {
            self.duplicate();
        }
        if command(Key::G) {
            self.make_object();
        }
        if command(Key::L) {
            self.arrange();
        }
        let events = ui.input(|i| i.events.clone());
        for event in events {
            match event {
                egui::Event::Copy => {
                    self.copy(ui.ctx());
                }
                egui::Event::Cut => {
                    if self.copy(ui.ctx()) {
                        self.delete_selection();
                    }
                }
                egui::Event::Paste(text) => self.paste(&text, pointer),
                _ => {}
            }
        }
    }

    /// The menu of a right click on the canvas: what can be done with the selection.
    pub(super) fn context_menu(&mut self, response: &egui::Response) {
        if self.mode != Mode::Edit {
            return;
        }
        egui::Popup::context_menu(response).show(|ui| {
            if self.crossing_menu(ui) {
                return;
            }
            let any = !self.selection.is_empty();
            let item = |ui: &mut egui::Ui, enabled: bool, text: &str, keys: &str| {
                ui.add_enabled(enabled, egui::Button::new(text).shortcut_text(keys))
            };
            // Not where there are no objects: only a Petri net.
            if self.no_objects_here().is_none()
                && item(ui, any, tr("Make Petri object"), "Ctrl+G")
                    .on_hover_text(tr(
                        "Put the selected nodes and objects into a new Petri object",
                    ))
                    .clicked()
            {
                self.make_object();
                ui.close();
            }
            if self.can_draw()
                && item(ui, any && self.tab.is_none(), tr("Find repeats"), "")
                    .on_hover_text(crate::repeats_ui::find_hint())
                    .clicked()
            {
                self.find_repeats();
                ui.close();
            }
            let arrange = if any {
                tr("Arrange selection")
            } else {
                tr("Arrange net")
            };
            if item(ui, true, arrange, "Ctrl+L").clicked() {
                self.arrange();
                ui.close();
            }
            ui.separator();
            if item(ui, any, tr("Copy"), "Ctrl+C").clicked() {
                self.copy(ui.ctx());
                ui.close();
            }
            if self.can_draw() && item(ui, any, tr("Duplicate"), "Ctrl+D").clicked() {
                self.duplicate();
                ui.close();
            }
            if item(ui, true, tr("Select all"), "Ctrl+A").clicked() {
                self.selection = diagram::select_all(&self.net);
                ui.close();
            }
            let arcs = self.selected_arcs();
            if !arcs.is_empty() {
                ui.separator();
                for (over, name) in [(true, tr("Bring to front")), (false, tr("Send to back"))] {
                    if item(ui, true, name, "").clicked() {
                        diagram::put_over(&mut self.net.arcs, &arcs, over);
                        ui.close();
                    }
                }
            }
            ui.separator();
            if item(ui, true, tr("Code"), "").clicked() {
                self.open_code();
                ui.close();
            }
            if !self.can_draw() {
                return;
            }
            ui.separator();
            if item(ui, any, tr("Delete"), "Del").clicked() {
                self.delete_selection();
                ui.close();
            }
        });
    }

    /// Copies the selected nodes and the arcs between them to the clipboard, as native JSON.
    pub(super) fn copy(&mut self, ctx: &egui::Context) -> bool {
        let items = diagram::with_references(&self.net, &self.selection);
        let fragment = diagram::extract(&self.net, &items);
        if fragment.places.is_empty() && fragment.transitions.is_empty() {
            self.info(tr(
                "Select nodes to copy: arcs are copied together with both their ends.",
            ));
            return false;
        }
        match petri_io::to_json(&fragment) {
            Ok(text) => {
                ctx.copy_text(text);
                let nodes = fragment.places.len() + fragment.transitions.len();
                self.info(trf!(
                    "Copied {nodes} nodes and {a} arcs.",
                    nodes,
                    a = fragment.arcs.len()
                ));
                true
            }
            Err(e) => {
                self.error(trf!("Could not copy: {e}", e = crate::i18n::problem(&e)));
                false
            }
        }
    }

    /// Pastes a fragment from the clipboard, centred under the pointer if it is on the canvas.
    fn paste(&mut self, text: &str, pointer: Option<Pos2>) {
        if self.refuses_drawing() {
            return;
        }
        let Ok(fragment) = petri_io::from_json(text) else {
            self.info(tr("The clipboard holds no part of a net."));
            return;
        };
        if let Err(e) = fragment.validate(&self.registry) {
            self.error(trf!("Cannot paste: {e}", e = crate::i18n::problem(&e)));
            return;
        }
        // Into a document that is only a Petri net, the net the fragment stands for.
        let nodes = fragment.places.len();
        let whole = |p: &petri_core::Place| p.reference.is_none_or(|r| (r.0 as usize) < nodes);
        let fragment = if self.allows_objects() {
            fragment
        } else if fragment.places.iter().all(whole) {
            crate::export::fused(&fragment)
        } else {
            self.error(crate::app::no_objects());
            return;
        };
        let offset = match (pointer, diagram::center(&fragment)) {
            (Some(pointer), Some(center)) => {
                geometry::snap(pointer, SNAP) - geometry::snap(center, SNAP)
            }
            _ => Vec2::splat(2.0 * GRID),
        };
        self.selection = diagram::merge(&mut self.net, &fragment, offset);
    }

    /// Copies the selected nodes next to themselves.
    fn duplicate(&mut self) {
        if self.refuses_drawing() {
            return;
        }
        let fragment = diagram::extract(&self.net, &self.selection);
        if fragment.places.is_empty() && fragment.transitions.is_empty() {
            return;
        }
        self.selection = diagram::merge(&mut self.net, &fragment, Vec2::splat(2.0 * GRID));
    }
}
