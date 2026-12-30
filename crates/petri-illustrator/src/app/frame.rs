//! A frame of the window: what is where, and what is kept between sessions.

use super::{
    App, CROSSING_SIZE_KEY, CROSSINGS_KEY, EXACT_MOVES_KEY, EXPORT_CROSSINGS_KEY,
    EXPORT_LANGUAGE_KEY, EXPORT_LINK_CROSSINGS_KEY, EXPORT_MARK_SIZES_KEY, LANGUAGE_KEY,
    LIBRARY_KEY, LINK_CROSSING_SIZE_KEY, LINK_CROSSINGS_KEY, Mode, PARAMETER_NAMES_KEY, Pending,
    RECENT_KEY, SHOW_LINKS_KEY, SHOW_ZERO_KEY, THEME_KEY, Tool, UPDATES_KEY,
};
use crate::i18n;
use crate::i18n::trf;
use eframe::egui;

impl App {
    /// The window with the net: menus, panels and the canvas.
    fn net_screen(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        if self.mode != Mode::Edit {
            egui::Panel::bottom("run").show(ui, |ui| self.run_bar(ui));
        }
        if !self.can_draw() {
            self.tool = Tool::Select;
            self.arc_from = None;
        }
        if self.mode == Mode::Edit && self.can_draw() {
            // The buttons with the same gap on both sides: the panel's width is theirs, the two
            // margins, and the separator line at its right edge.
            let gap = crate::tools_ui::RAIL_GAP;
            let frame = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin {
                left: gap,
                right: gap,
                top: 4,
                bottom: 4,
            });
            let line = ui.visuals().widgets.noninteractive.bg_stroke.width;
            egui::Panel::left("tools")
                .resizable(false)
                .frame(frame)
                .exact_size(crate::tools_ui::BUTTON + 2.0 * f32::from(gap) + line)
                .show(ui, |ui| self.tool_rail(ui));
        }
        // The side panels keep the same margin at the top as at the sides.
        let side = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::same(8));
        if self.shows_templates_panel() {
            egui::Panel::left("templates")
                .resizable(true)
                .frame(side)
                .default_size(180.0)
                .show(ui, |ui| self.templates_panel(ui));
        }
        if self.shows_tabs() {
            egui::Panel::top("tabs").show(ui, |ui| self.tabs(ui));
        }
        egui::Panel::right("properties")
            .resizable(true)
            .frame(side)
            .default_size(270.0)
            .show(ui, |ui| self.properties(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.canvas(ui));
    }

    /// What must happen in a minimized window too: asking about unsaved changes before it closes,
    /// and answering AI assistants.
    pub(crate) fn before_frame(&mut self, ctx: &egui::Context) {
        let hidden = ctx.input(|i| i.viewport().visible()) == Some(false);
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
            if hidden {
                // To show the question.
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        if self.receive_calls() && hidden {
            // The tools work within a frame: ask for one though nobody sees it.
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
        }
    }
}

impl eframe::App for App {
    /// The window's background under the panels: their own colour. eframe's default is a
    /// near-black, which shows as a dark seam where a panel's edge falls between two pixels
    /// (at a display scale such as 125 %).
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, THEME_KEY, &self.theme);
        eframe::set_value(storage, LANGUAGE_KEY, &i18n::language().code());
        eframe::set_value(
            storage,
            super::NOTATION_KEY,
            &crate::numbers::notation().id(),
        );
        let colours = crate::chart::Colouring::chosen().id();
        eframe::set_value(storage, super::MAP_COLOURS_KEY, &colours);
        if let Some(language) = self.export.language {
            eframe::set_value(storage, EXPORT_LANGUAGE_KEY, &language.code());
        }
        // Nothing: as in the window.
        let id = |style: Option<petri_core::CrossingStyle>| style.map_or("", |s| s.id());
        eframe::set_value(storage, EXPORT_CROSSINGS_KEY, &id(self.export.crossings));
        eframe::set_value(storage, CROSSINGS_KEY, &self.crossings.id());
        eframe::set_value(storage, CROSSING_SIZE_KEY, &self.crossing_size);
        let links = id(self.export.link_crossings);
        eframe::set_value(storage, EXPORT_LINK_CROSSINGS_KEY, &links);
        eframe::set_value(storage, EXPORT_MARK_SIZES_KEY, &self.export.mark_sizes);
        eframe::set_value(storage, LINK_CROSSINGS_KEY, &self.link_crossings.id());
        eframe::set_value(storage, LINK_CROSSING_SIZE_KEY, &self.link_crossing_size);
        eframe::set_value(storage, RECENT_KEY, &self.recent);
        eframe::set_value(storage, SHOW_ZERO_KEY, &self.show_zero_parameters);
        eframe::set_value(storage, PARAMETER_NAMES_KEY, &self.parameter_names);
        eframe::set_value(storage, SHOW_LINKS_KEY, &self.show_links);
        eframe::set_value(storage, EXACT_MOVES_KEY, &self.sim.exact_moves);
        eframe::set_value(storage, UPDATES_KEY, &self.updates.at_start);
        if let Ok(json) = serde_json::to_string(&self.library) {
            eframe::set_value(storage, LIBRARY_KEY, &json);
        }
    }

    /// Runs before each frame, and alone, without `ui`, while the window is minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.before_frame(ctx);
        if let Some(wait) = self.keep_unsaved() {
            ctx.request_repaint_after(wait);
        }
    }

    fn on_exit(&mut self) {
        self.finish_keeping();
        // Closed with an answer about what is unsaved, or with nothing to ask about.
        if self.allow_close || !self.dirty() {
            self.end_recovery();
            self.updates.closing();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if self.start_minimized && ctx.cumulative_frame_nr() >= 1 {
            // The window exists only after the first frame.
            self.start_minimized = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        self.shortcuts(&ctx);
        self.serve_mcp(&ctx);
        if self.mode == Mode::Simulate && self.sim.is_running() {
            // Real time since the last frame; a long pause (window dragged, …) counts as 0.1 s.
            let seconds = f64::from(ctx.input(|i| i.unstable_dt).min(0.1));
            match self.sim.tick(&self.net, &self.registry, seconds) {
                Ok(true) => match self.sim.take_outcome() {
                    Some(outcome) => self.info(outcome),
                    None => self.status = None,
                },
                Ok(false) => {}
                Err(e) => self.error(trf!(
                    "Simulation stopped: {e}",
                    e = crate::i18n::problem(&e)
                )),
            }
            ctx.request_repaint();
        } else if self.mode != Mode::Simulate {
            self.sim.stop();
        }
        let net = &self.net;
        self.selection.retain(|s| s.exists(net));

        if self.tree.is_some() {
            self.tree_screen(ui);
        } else {
            self.net_screen(ui);
        }

        if self.recovery.found.is_empty() {
            self.new_window(&ctx);
        }
        self.recovery_window(&ctx);
        self.unsaved_dialog(&ctx);
        self.draft_window(&ctx);
        self.colours_off_window(&ctx);
        self.copies_window(&ctx);
        self.distribution_window(&ctx);
        self.series_window(&ctx);
        self.export_window(&ctx);
        self.code_window(&ctx);
        self.mcp_window(&ctx);
        self.help_window(&ctx);
        self.library_windows(&ctx);
        self.update_window(&ctx);

        if self.mode == Mode::Edit {
            self.keep_consistent();
        }
        self.check_repeats();

        // One undo step per finished gesture: not while dragging or typing.
        let busy =
            self.drag.is_some() || ctx.egui_is_using_pointer() || ctx.egui_wants_keyboard_input();
        if self.mode == Mode::Edit && !busy {
            self.history.commit(&self.document());
        }
        self.update_title(&ctx);
    }
}
