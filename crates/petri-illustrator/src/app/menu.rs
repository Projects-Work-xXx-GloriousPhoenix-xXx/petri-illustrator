//! The menu bar, the toolbar and their shortcuts.

use super::{App, MODE_SHORTCUTS, Mode, Pending};
use crate::i18n::{tr, trf};
use crate::numbers::{self, Notation};
use crate::tools_ui::{
    action_button, paint_pause, paint_reset, paint_run, paint_step, paint_step_back,
};
use eframe::egui;
use eframe::egui::{Key, KeyboardShortcut, Modifiers};

const SHORTCUT_NEW: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);

const SHORTCUT_OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);

const SHORTCUT_SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);

const SHORTCUT_SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);

const SHORTCUT_UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);

const SHORTCUT_REDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);

const SHORTCUT_REDO_ALT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);

const SHORTCUT_TREE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::T);

impl App {
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        // Under the reachability tree the net is not seen: its keys rest.
        if ctx.egui_wants_keyboard_input() || self.asks() || self.tree.is_some() {
            return;
        }
        let consume = |s: &KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(s));
        // Shift variants first: a shortcut without Shift also matches with Shift held.
        if consume(&SHORTCUT_SAVE_AS) {
            self.request_save(ctx, true, None);
        } else if consume(&SHORTCUT_SAVE) {
            self.request_save(ctx, false, None);
        }
        if consume(&SHORTCUT_REDO_ALT) || consume(&SHORTCUT_REDO) {
            self.redo();
        } else if consume(&SHORTCUT_UNDO) {
            self.undo();
        }
        if consume(&SHORTCUT_NEW) {
            self.ask_new();
        }
        if consume(&SHORTCUT_OPEN) {
            self.request(ctx, Pending::Open);
        }
        if consume(&SHORTCUT_TREE) {
            self.open_tree(false);
        }
        // Before the canvas's tool keys, which would take Shift+T for the Transition tool.
        for (mode, shortcut) in &MODE_SHORTCUTS {
            if consume(shortcut) {
                self.set_mode(*mode);
            }
        }
    }

    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::MenuBar::new().ui(ui, |ui| {
            // Room around File, Edit and View, so that their highlight does not hug the word.
            ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
            ui.menu_button(tr("File"), |ui| {
                if shortcut_button(ui, tr("New"), &SHORTCUT_NEW).clicked() {
                    self.ask_new();
                }
                if shortcut_button(ui, tr("Open"), &SHORTCUT_OPEN).clicked() {
                    self.request(&ctx, Pending::Open);
                }
                ui.add_enabled_ui(!self.recent.is_empty(), |ui| {
                    ui.menu_button(tr("Open Recent"), |ui| {
                        let mut chosen = None;
                        for path in &self.recent {
                            let name = path.file_name().map_or_else(
                                || path.display().to_string(),
                                |n| n.to_string_lossy().into_owned(),
                            );
                            if ui
                                .button(name)
                                .on_hover_text(path.display().to_string())
                                .clicked()
                            {
                                chosen = Some(path.clone());
                            }
                        }
                        ui.separator();
                        if ui.button(tr("Clear the list")).clicked() {
                            self.recent.clear();
                        }
                        if let Some(path) = chosen {
                            self.request(&ctx, Pending::OpenPath(path));
                        }
                    });
                });
                ui.separator();
                if shortcut_button(ui, tr("Save"), &SHORTCUT_SAVE).clicked() {
                    self.request_save(&ctx, false, None);
                }
                if shortcut_button(ui, tr("Save as"), &SHORTCUT_SAVE_AS).clicked() {
                    self.request_save(&ctx, true, None);
                }
                ui.separator();
                if ui
                    .button(tr("Export picture"))
                    .on_hover_text(tr("The net, its objects or templates as SVG or PNG"))
                    .clicked()
                {
                    self.export.open = true;
                }
                if ui
                    .button(tr("Code"))
                    .on_hover_text(tr(
                        "The function in Rust that builds the selected object, or the whole net",
                    ))
                    .clicked()
                {
                    self.open_code();
                }
                ui.separator();
                if ui.button(tr("Quit")).clicked() {
                    self.request(&ctx, Pending::Quit);
                }
            });
            ui.menu_button(tr("Edit"), |ui| {
                let editing = self.mode == Mode::Edit;
                let undo = shortcut_button_enabled(
                    ui,
                    editing && self.history.can_undo(&self.document()),
                    tr("Undo"),
                    &SHORTCUT_UNDO,
                );
                if undo.clicked() {
                    self.undo();
                }
                let redo = shortcut_button_enabled(
                    ui,
                    editing && self.history.can_redo(),
                    tr("Redo"),
                    &SHORTCUT_REDO,
                );
                if redo.clicked() {
                    self.redo();
                }
                ui.separator();
                let can_draw = self.can_draw();
                let delete = ui
                    .add_enabled(
                        editing
                            && (can_draw || self.selected_bend().is_some())
                            && !self.selection.is_empty(),
                        egui::Button::new(tr("Delete")).shortcut_text("Del"),
                    )
                    .on_disabled_hover_text(self.tool_hint());
                if delete.clicked() {
                    self.delete_key();
                }
                let refused = self.no_objects_here();
                let mut group = ui
                    .add_enabled(
                        editing && refused.is_none() && !self.selection.is_empty(),
                        egui::Button::new(tr("Make Petri object")).shortcut_text("Ctrl+G"),
                    )
                    .on_hover_text(tr("Put the selected nodes into a new Petri object"));
                if let Some(why) = refused {
                    group = group.on_disabled_hover_text(why);
                }
                if group.clicked() {
                    self.make_object();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        editing && can_draw && self.tab.is_none() && !self.selection.is_empty(),
                        egui::Button::new(tr("Find repeats")),
                    )
                    .on_hover_text(crate::repeats_ui::find_hint())
                    .clicked()
                {
                    self.find_repeats();
                    ui.close();
                }
                let arrange = ui
                    .add_enabled(
                        editing,
                        egui::Button::new(if self.selection.is_empty() {
                            tr("Arrange net")
                        } else {
                            tr("Arrange selection")
                        })
                        .shortcut_text("Ctrl+L"),
                    )
                    .on_hover_text(tr(
                        "Lay the nodes out left to right along the flow, on the grid; Petri \
                         objects as whole blocks. With a selection, only the selected nodes \
                         and objects. Undo puts them back.",
                    ));
                if arrange.clicked() {
                    self.arrange();
                    ui.close();
                }
            });
            ui.menu_button(tr("View"), |ui| {
                if ui
                    .add(egui::Button::new(tr("Fit net to window")).shortcut_text("F"))
                    .clicked()
                {
                    self.fit_requested = true;
                }
                if ui
                    .add(egui::Button::new(tr("Go to the origin")).shortcut_text("H"))
                    .on_hover_text(tr("The origin of the grid to the middle of the canvas"))
                    .clicked()
                {
                    self.home_requested = true;
                }
                if ui.button(tr("Zoom 100%")).clicked() {
                    self.view.zoom = 1.0;
                }
                ui.separator();
                if shortcut_button(ui, tr("Reachability tree"), &SHORTCUT_TREE)
                    .on_hover_text(tr(
                        "All markings the net can come to from the initial one, and by which \
                         transitions",
                    ))
                    .clicked()
                {
                    self.open_tree(false);
                    ui.close();
                }
                ui.separator();
                ui.checkbox(
                    &mut self.show_zero_parameters,
                    tr("Show zero delays and priorities"),
                )
                .on_hover_text(tr(
                    "Under each transition, also d = 0 and p = 0 (hidden by default)",
                ));
                ui.checkbox(
                    &mut self.parameter_names,
                    tr("Show names of model parameters"),
                )
                .on_hover_text(tr(
                    "In places, on arcs and under transitions, the name of the parameter a field is \
                     bound to, such as n, in place of its value, 25. In a run places show their \
                     tokens",
                ));
                if self.allows_objects() {
                    let view = self.net.view;
                    if self.take_layout_button(ui, view) {
                        self.take_layout(view);
                        ui.close();
                    }
                }
                if self.shows_objects() {
                    ui.checkbox(&mut self.show_links, tr("Show links between Petri objects"))
                        .on_hover_text(tr(
                            "A dashed line from every reference place to the place it stands for; \
                             otherwise only for the selected or hovered one",
                        ));
                }
                ui.checkbox(
                    &mut self.sim.exact_moves,
                    tr("Show every token move in a run"),
                )
                .on_hover_text(tr(
                    "At a set speed the run stops for a moment where firings end, so the \
                         tokens they put out show in the places even when another firing takes \
                         them at once. Off: a plain run, shown as it is at each frame",
                ));
                ui.separator();
                ui.label(tr("Crossing lines"));
                self.crossing_choices(ui);
                ui.separator();
                ui.label(tr("Large numbers of tokens"));
                for notation in Notation::ALL {
                    let text = format!("{}: {}", notation.name(), notation.write(250_000));
                    let chosen = numbers::notation() == notation;
                    let choice = ui.radio(chosen, text).on_hover_text(notation.hint());
                    if choice.clicked() {
                        numbers::set_notation(notation);
                    }
                }
                ui.separator();
                ui.label(tr("Theme"));
                for (theme, name) in [
                    (egui::ThemePreference::Light, tr("Light")),
                    (egui::ThemePreference::Dark, tr("Dark")),
                    (egui::ThemePreference::System, tr("As in the system")),
                ] {
                    if ui.radio(self.theme == theme, name).clicked() {
                        self.theme = theme;
                        ui.ctx().set_theme(theme);
                    }
                }
                ui.separator();
                Self::language_menu(ui);
            });
            ui.menu_button(tr("Library"), |ui| self.library_menu(ui));
            // Stays open while a port is typed in it.
            let stays = egui::containers::menu::MenuConfig::new()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            egui::containers::menu::MenuButton::new("MCP")
                .config(stays)
                .ui(ui, |ui| self.mcp_menu(ui));
            ui.menu_button(tr("Help"), |ui| self.help_menu(ui));
            self.update_button(ui);
        });
    }

    pub(crate) fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            self.mode_switch(ui);
            self.view_switch(ui);
        });
    }

    /// The bar under the canvas in the modes that run the net: what makes it go, and in the
    /// simulation the times and the speed.
    pub(crate) fn run_bar(&mut self, ui: &mut egui::Ui) {
        if self.mode == Mode::Play {
            ui.horizontal(|ui| {
                ui.set_min_height(self.sim.buttons_size.y);
                ui.label(trf!("Fired: {fired}", fired = self.fired));
                self.at_the_right(ui, Self::game_buttons);
            });
            return;
        }
        let row = ui.available_width();
        if self.sim.bar_width > row {
            // Where nothing can push them out of the window.
            ui.horizontal(|ui| self.sim.settings(ui));
            ui.horizontal(|ui| self.at_the_right(ui, Self::run_buttons));
            return;
        }
        ui.horizontal(|ui| {
            // All on one level: the buttons are the highest.
            ui.set_min_height(self.sim.buttons_size.y);
            let fields = ui.scope(|ui| self.sim.settings(ui)).response.rect.width();
            self.at_the_right(ui, Self::run_buttons);
            let between = 4.0 * ui.spacing().item_spacing.x;
            self.sim.bar_width = fields + between + self.sim.buttons_size.x;
        });
        // It has grown out of the window: the next pass puts it in rows.
        if self.sim.bar_width > row {
            ui.ctx().request_discard("the bar needs another row");
        }
    }

    /// Buttons at the right end of a row, as large as they were the last time.
    fn at_the_right(&mut self, ui: &mut egui::Ui, buttons: fn(&mut Self, &mut egui::Ui)) {
        let room = ui.available_width() - self.sim.buttons_size.x;
        ui.add_space(room.max(0.0));
        let size = (ui.scope(|ui| buttons(self, ui))).response.rect.size();
        if (size - self.sim.buttons_size).length() > 0.5 {
            self.sim.buttons_size = size;
            ui.ctx().request_discard("the buttons are of another size");
        }
    }

    /// Step back, Step and Reset of the token game.
    fn game_buttons(&mut self, ui: &mut egui::Ui) {
        if action_button(
            ui,
            !self.past.is_empty(),
            false,
            tr("Step back"),
            paint_step_back,
        )
        .on_hover_text(tr("Take the last firing back"))
        .clicked()
        {
            self.unfire();
        }
        if action_button(ui, true, true, tr("Step"), paint_step)
            .on_hover_text(tr("Fire the most preferred enabled transition"))
            .clicked()
        {
            self.step();
        }
        if action_button(ui, true, false, tr("Reset"), paint_reset)
            .on_hover_text(tr("Back to the initial marking"))
            .clicked()
        {
            self.restart_game();
            self.status = None;
        }
    }

    /// Step back, Run or Pause, Step and Reset.
    fn run_buttons(&mut self, ui: &mut egui::Ui) {
        let running = self.sim.is_running();
        let back = self.sim.can_step_back();
        if action_button(ui, back, false, tr("Step back"), paint_step_back)
            .on_hover_text(tr(
                "Undo the last single thing: the run goes on from there as before",
            ))
            .clicked()
        {
            match self.sim.step_back(&self.net, &self.registry) {
                Ok(Some(time)) => self.info(format!("t = {time:.3}")),
                Ok(None) => {}
                Err(e) => self.report(Err(e)),
            }
        }
        if running {
            if action_button(ui, true, true, tr("Pause"), paint_pause)
                .on_hover_text(tr("Pause the run; Run goes on from here"))
                .clicked()
            {
                self.sim.stop();
            }
        } else if action_button(ui, true, true, tr("Run"), paint_run)
            .on_hover_text(tr("Go on to the end time"))
            .clicked()
        {
            let result = self.sim.run(&self.net, &self.registry);
            self.report(result.map(|()| true));
        }
        if action_button(ui, !running, false, tr("Step"), paint_step)
            .on_hover_text(tr("Do the next single thing: one firing starts or ends"))
            .clicked()
        {
            match self.sim.step(&self.net, &self.registry) {
                Ok(Some(what)) => self.info(format!("t = {what}")),
                other => self.report(other.map(|_| false)),
            }
        }
        if action_button(ui, true, false, tr("Reset"), paint_reset)
            .on_hover_text(tr("Back to time 0 (with the current seed and settings)"))
            .clicked()
        {
            self.sim.reset();
            self.status = None;
        }
    }
}

fn shortcut_button(ui: &mut egui::Ui, text: &str, shortcut: &KeyboardShortcut) -> egui::Response {
    shortcut_button_enabled(ui, true, text, shortcut)
}

fn shortcut_button_enabled(
    ui: &mut egui::Ui,
    enabled: bool,
    text: &str,
    shortcut: &KeyboardShortcut,
) -> egui::Response {
    let shortcut = ui.ctx().format_shortcut(shortcut);
    ui.add_enabled(enabled, egui::Button::new(text).shortcut_text(shortcut))
}
