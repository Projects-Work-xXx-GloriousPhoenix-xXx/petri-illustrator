//! Application state, menus, side panels and file handling.

use std::path::PathBuf;

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText};
use petri_core::{ArcKindRegistry, Direction, LabelPosition, Marking, Net, TransitionId};

use crate::canvas::{Drag, View};
use crate::diagram::{self, Node, Selection};
use crate::history::History;
use crate::labels;

const SHORTCUT_NEW: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
const SHORTCUT_OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SHORTCUT_SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const SHORTCUT_SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
const SHORTCUT_UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const SHORTCUT_REDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
const SHORTCUT_REDO_ALT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Select,
    Place,
    Transition,
    Arc,
}

impl Tool {
    pub(crate) const ALL: [Self; 4] = [Self::Select, Self::Place, Self::Transition, Self::Arc];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Place => "Place",
            Self::Transition => "Transition",
            Self::Arc => "Arc",
        }
    }

    pub(crate) fn key(self) -> Key {
        match self {
            Self::Select => Key::V,
            Self::Place => Key::P,
            Self::Transition => Key::T,
            Self::Arc => Key::A,
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Select => {
                "Drag a node to move it, drag empty space to pan. Del removes the selection."
            }
            Self::Place => "Click on empty space to add a place.",
            Self::Transition => "Click on empty space to add a transition.",
            Self::Arc => {
                "Drag from a place to a transition (or back), or click one and then the other."
            }
        }
    }
}

/// Editing the net, or playing the token game on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Edit,
    Play,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    New,
    Open,
    Quit,
}

#[derive(Debug)]
pub(crate) struct Status {
    pub(crate) text: String,
    pub(crate) error: bool,
}

#[derive(Debug)]
pub(crate) struct App {
    pub(crate) net: Net,
    pub(crate) registry: ArcKindRegistry,
    path: Option<PathBuf>,
    saved: Net,
    history: History,

    pub(crate) tool: Tool,
    pub(crate) arc_kind: &'static str,
    pub(crate) selection: Option<Selection>,
    pub(crate) mode: Mode,
    /// Marking during the token game.
    pub(crate) marking: Marking,
    pub(crate) fired: u64,

    pub(crate) view: View,
    pub(crate) drag: Option<Drag>,
    /// First end of an arc drawn by two clicks.
    pub(crate) arc_from: Option<Node>,
    pub(crate) fit_requested: bool,

    pub(crate) status: Option<Status>,
    pending: Option<Pending>,
    allow_close: bool,
    title: String,
}

impl Default for App {
    fn default() -> Self {
        let net = Net::new("Untitled");
        Self {
            registry: ArcKindRegistry::with_builtins(),
            path: None,
            saved: net.clone(),
            history: History::new(&net),
            marking: net.initial_marking(),
            net,
            tool: Tool::Select,
            arc_kind: "standard",
            selection: None,
            mode: Mode::Edit,
            fired: 0,
            view: View::default(),
            drag: None,
            arc_from: None,
            fit_requested: false,
            status: None,
            pending: None,
            allow_close: false,
            title: String::new(),
        }
    }
}

impl App {
    pub(crate) fn info(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            error: false,
        });
    }

    pub(crate) fn error(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            error: true,
        });
    }

    fn dirty(&self) -> bool {
        self.net != self.saved
    }

    pub(crate) fn hint(&self) -> &'static str {
        match self.mode {
            Mode::Edit => self.tool.hint(),
            Mode::Play => "Click an enabled (green) transition to fire it.",
        }
    }

    // ---- files -------------------------------------------------------------------------

    fn load(&mut self, net: Net, path: Option<PathBuf>) {
        self.history = History::new(&net);
        self.saved = net.clone();
        self.marking = net.initial_marking();
        self.net = net;
        self.path = path;
        self.selection = None;
        self.drag = None;
        self.arc_from = None;
        self.mode = Mode::Edit;
        self.fit_requested = true;
    }

    fn new_net(&mut self) {
        self.load(Net::new("Untitled"), None);
        self.view = View::default();
        self.fit_requested = false;
        self.info("New net.");
    }

    fn open(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Petri net", &["json"])
            .pick_file()
        else {
            return;
        };
        let result = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| petri_io::from_json(&text).map_err(|e| e.to_string()));
        match result {
            Ok(net) => {
                let invalid = net.validate(&self.registry).err();
                self.load(net, Some(path.clone()));
                match invalid {
                    Some(e) => self.error(format!("Opened {}, but: {e}", path.display())),
                    None => self.info(format!("Opened {}.", path.display())),
                }
            }
            Err(e) => self.error(format!("Could not open {}: {e}", path.display())),
        }
    }

    /// Saves to the current file, asking for one if there is none. Returns whether it saved.
    fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(path) => self.write(path),
            None => self.save_as(),
        }
    }

    fn save_as(&mut self) -> bool {
        let name = if self.net.name.trim().is_empty() {
            "net".to_owned()
        } else {
            self.net.name.trim().to_owned()
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Petri net", &["json"])
            .set_file_name(format!("{name}.json"))
            .save_file()
        else {
            return false;
        };
        self.write(path)
    }

    fn write(&mut self, path: PathBuf) -> bool {
        let result = petri_io::to_json(&self.net)
            .map_err(|e| e.to_string())
            .and_then(|text| std::fs::write(&path, text).map_err(|e| e.to_string()));
        match result {
            Ok(()) => {
                self.saved = self.net.clone();
                self.info(format!("Saved {}.", path.display()));
                self.path = Some(path);
                true
            }
            Err(e) => {
                self.error(format!("Could not save {}: {e}", path.display()));
                false
            }
        }
    }

    /// Runs `action` now, or first asks about unsaved changes.
    fn request(&mut self, ctx: &egui::Context, action: Pending) {
        if self.dirty() {
            self.pending = Some(action);
        } else {
            self.perform(ctx, action);
        }
    }

    fn perform(&mut self, ctx: &egui::Context, action: Pending) {
        match action {
            Pending::New => self.new_net(),
            Pending::Open => self.open(),
            Pending::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    // ---- editing -------------------------------------------------------------------------

    fn undo(&mut self) {
        if self.mode == Mode::Edit && self.history.undo(&mut self.net) {
            self.drag = None;
        }
    }

    fn redo(&mut self) {
        if self.mode == Mode::Edit && self.history.redo(&mut self.net) {
            self.drag = None;
        }
    }

    pub(crate) fn delete_selection(&mut self) {
        if self.mode != Mode::Edit {
            return;
        }
        if let Some(selection) = self.selection.take() {
            diagram::delete(&mut self.net, selection);
        }
    }

    pub(crate) fn set_mode(&mut self, mode: Mode) {
        if mode == self.mode {
            return;
        }
        if mode == Mode::Play {
            if let Err(e) = self.net.validate(&self.registry) {
                self.error(format!("Cannot start the token game: {e}"));
                return;
            }
            self.marking = self.net.initial_marking();
            self.fired = 0;
            self.drag = None;
            self.arc_from = None;
            self.status = None;
        }
        self.mode = mode;
    }

    /// Transitions enabled in the current marking, most preferred first.
    pub(crate) fn enabled(&self) -> Vec<TransitionId> {
        petri_sim::enabled_by_preference(&self.net, &self.marking, &self.registry)
            .unwrap_or_default()
    }

    pub(crate) fn fire(&mut self, t: TransitionId) {
        let name = self.net.transitions[t.0 as usize].name.clone();
        match self.net.fire(t, &mut self.marking, &self.registry) {
            Ok(()) => {
                self.fired += 1;
                self.info(format!("Fired {name}."));
            }
            Err(e) => self.error(format!("{name}: {e}")),
        }
    }

    fn step(&mut self) {
        match self.enabled().first() {
            Some(&t) => self.fire(t),
            None => self.info("No transition is enabled: the net is dead in this marking."),
        }
    }

    // ---- frame -----------------------------------------------------------------------------

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let consume = |s: &KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(s));
        // Shift variants first: a shortcut without Shift also matches with Shift held.
        if consume(&SHORTCUT_SAVE_AS) {
            self.save_as();
        } else if consume(&SHORTCUT_SAVE) {
            self.save();
        }
        if consume(&SHORTCUT_REDO_ALT) || consume(&SHORTCUT_REDO) {
            self.redo();
        } else if consume(&SHORTCUT_UNDO) {
            self.undo();
        }
        if consume(&SHORTCUT_NEW) {
            self.request(ctx, Pending::New);
        }
        if consume(&SHORTCUT_OPEN) {
            self.request(ctx, Pending::Open);
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if shortcut_button(ui, "New", &SHORTCUT_NEW).clicked() {
                    self.request(&ctx, Pending::New);
                }
                if shortcut_button(ui, "Open…", &SHORTCUT_OPEN).clicked() {
                    self.request(&ctx, Pending::Open);
                }
                ui.separator();
                if shortcut_button(ui, "Save", &SHORTCUT_SAVE).clicked() {
                    self.save();
                }
                if shortcut_button(ui, "Save as…", &SHORTCUT_SAVE_AS).clicked() {
                    self.save_as();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    self.request(&ctx, Pending::Quit);
                }
            });
            ui.menu_button("Edit", |ui| {
                let editing = self.mode == Mode::Edit;
                let undo = shortcut_button_enabled(
                    ui,
                    editing && self.history.can_undo(&self.net),
                    "Undo",
                    &SHORTCUT_UNDO,
                );
                if undo.clicked() {
                    self.undo();
                }
                let redo = shortcut_button_enabled(
                    ui,
                    editing && self.history.can_redo(),
                    "Redo",
                    &SHORTCUT_REDO,
                );
                if redo.clicked() {
                    self.redo();
                }
                ui.separator();
                let delete = ui.add_enabled(
                    editing && self.selection.is_some(),
                    egui::Button::new("Delete").shortcut_text("Del"),
                );
                if delete.clicked() {
                    self.delete_selection();
                }
            });
            ui.menu_button("View", |ui| {
                if ui
                    .add(egui::Button::new("Fit net to window").shortcut_text("F"))
                    .clicked()
                {
                    self.fit_requested = true;
                }
                if ui.button("Zoom 100%").clicked() {
                    self.view.zoom = 1.0;
                }
            });
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.mode, Mode::Edit, "Edit")
                .on_hover_text("Draw and change the net");
            let play = ui
                .selectable_label(self.mode == Mode::Play, "Token game")
                .on_hover_text("Fire transitions by hand, starting from the initial marking");
            if play.clicked() {
                self.set_mode(Mode::Play);
            }
            ui.separator();

            match self.mode {
                Mode::Edit => {
                    for tool in Tool::ALL {
                        let response = ui
                            .selectable_value(&mut self.tool, tool, tool.label())
                            .on_hover_text(format!("{} ({})", tool.hint(), tool.key().name()));
                        if response.clicked() {
                            self.arc_from = None;
                        }
                    }
                    ui.separator();
                    ui.label("Arc kind:");
                    let kinds: Vec<&'static str> = self.registry.ids().collect();
                    egui::ComboBox::from_id_salt("arc-kind")
                        .selected_text(self.arc_kind)
                        .show_ui(ui, |ui| {
                            for kind in kinds {
                                ui.selectable_value(&mut self.arc_kind, kind, kind);
                            }
                        });
                }
                Mode::Play => {
                    if ui
                        .button("Step")
                        .on_hover_text("Fire the most preferred enabled transition")
                        .clicked()
                    {
                        self.step();
                    }
                    if ui
                        .button("Reset")
                        .on_hover_text("Back to the initial marking")
                        .clicked()
                    {
                        self.marking = self.net.initial_marking();
                        self.fired = 0;
                        self.status = None;
                    }
                    ui.label(format!("Fired: {}", self.fired));
                }
            }
        });
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| match self.mode {
            Mode::Edit => self.edit_properties(ui),
            Mode::Play => self.play_properties(ui),
        });
    }

    fn edit_properties(&mut self, ui: &mut egui::Ui) {
        ui.heading("Net");
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut self.net.name);
        });
        ui.label(format!(
            "{} places, {} transitions, {} arcs",
            self.net.places.len(),
            self.net.transitions.len(),
            self.net.arcs.len()
        ));
        ui.separator();

        let Some(selection) = self.selection else {
            ui.label(RichText::new("Nothing selected.").weak());
            ui.label(RichText::new(self.tool.hint()).weak());
            return;
        };
        let delete = match selection {
            Selection::Node(Node::Place(id)) => {
                ui.heading("Place");
                let place = &mut self.net.places[id.0 as usize];
                egui::Grid::new("place").num_columns(2).show(ui, |ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut place.name);
                    ui.end_row();
                    ui.label("Initial tokens");
                    ui.add(egui::DragValue::new(&mut place.initial_tokens).speed(0.1));
                    ui.end_row();
                    ui.label("Label")
                        .on_hover_text("Where the name is drawn; auto avoids arcs and other nodes");
                    label_picker(ui, &mut place.label);
                    ui.end_row();
                });
                ui.button("Delete place").clicked()
            }
            Selection::Node(Node::Transition(id)) => {
                ui.heading("Transition");
                let transition = &mut self.net.transitions[id.0 as usize];
                egui::Grid::new("transition").num_columns(2).show(ui, |ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut transition.name);
                    ui.end_row();
                    ui.label("Priority")
                        .on_hover_text("Static priority: higher fires first in a conflict");
                    ui.add(egui::DragValue::new(&mut transition.priority).speed(0.1));
                    ui.end_row();
                    ui.label("Label")
                        .on_hover_text("Where the name is drawn; auto avoids arcs and other nodes");
                    label_picker(ui, &mut transition.label);
                    ui.end_row();
                });
                ui.button("Delete transition").clicked()
            }
            Selection::Arc(index) => {
                ui.heading("Arc");
                let place = Node::Place(self.net.arcs[index].place)
                    .name(&self.net)
                    .to_owned();
                let transition = Node::Transition(self.net.arcs[index].transition)
                    .name(&self.net)
                    .to_owned();
                let kinds: Vec<&'static str> = self.registry.ids().collect();
                let arc = &mut self.net.arcs[index];
                egui::Grid::new("arc").num_columns(2).show(ui, |ui| {
                    ui.label("From → to");
                    ui.label(match arc.direction {
                        Direction::Input => format!("{place} → {transition}"),
                        Direction::Output => format!("{transition} → {place}"),
                    });
                    ui.end_row();
                    ui.label("Weight");
                    ui.add(
                        egui::DragValue::new(&mut arc.weight)
                            .speed(0.1)
                            .range(1..=u64::MAX),
                    );
                    ui.end_row();
                    ui.label("Kind");
                    match arc.direction {
                        Direction::Input => {
                            egui::ComboBox::from_id_salt("selected-arc-kind")
                                .selected_text(arc.kind.as_str())
                                .show_ui(ui, |ui| {
                                    for kind in kinds {
                                        ui.selectable_value(&mut arc.kind, kind.to_owned(), kind);
                                    }
                                });
                        }
                        Direction::Output => {
                            ui.label("standard")
                                .on_hover_text("Output arcs are always standard");
                        }
                    }
                    ui.end_row();
                });
                ui.button("Delete arc").clicked()
            }
        };
        if delete {
            self.delete_selection();
        }
    }

    fn play_properties(&mut self, ui: &mut egui::Ui) {
        ui.heading("Marking");
        egui::Grid::new("marking").striped(true).show(ui, |ui| {
            for (place, tokens) in self.net.places.iter().zip(self.marking.as_slice()) {
                ui.label(&place.name);
                ui.label(tokens.to_string());
                ui.end_row();
            }
        });
        ui.separator();
        ui.heading("Enabled");
        let enabled = self.enabled();
        if enabled.is_empty() {
            ui.label(RichText::new("None: the net is dead.").weak());
        }
        let mut fire = None;
        for (rank, &t) in enabled.iter().enumerate() {
            let transition = &self.net.transitions[t.0 as usize];
            let dynamic = self
                .net
                .dynamic_priority(t, &self.marking, &self.registry)
                .unwrap_or(0);
            let text = format!(
                "{}. {}  (dynamic {dynamic}, static {})",
                rank + 1,
                transition.name,
                transition.priority
            );
            if ui
                .button(text)
                .on_hover_text("Fire this transition")
                .clicked()
            {
                fire = Some(t);
            }
        }
        if let Some(t) = fire {
            self.fire(t);
        }
        ui.label(
            RichText::new("Order: dynamic priority, then static priority.")
                .weak()
                .small(),
        );
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            match &self.status {
                Some(status) if status.error => {
                    ui.colored_label(ui.visuals().error_fg_color, &status.text);
                }
                Some(status) => {
                    ui.label(&status.text);
                }
                None => {
                    ui.label(RichText::new(self.hint()).weak());
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("{:.0}%", self.view.zoom * 100.0));
            });
        });
    }

    fn unsaved_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending else {
            return;
        };
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("unsaved")).show(ctx, |ui| {
            ui.heading("Unsaved changes");
            ui.label(format!("Save the changes to “{}”?", self.net.name));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some(true);
                }
                if ui.button("Don't save").clicked() {
                    choice = Some(false);
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.pending = None;
                }
            });
        });
        if let Some(save) = choice {
            self.pending = None;
            if !save || self.save() {
                self.perform(ctx, action);
            }
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let file = self.path.as_ref().and_then(|p| p.file_name()).map_or_else(
            || "Untitled".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let mark = if self.dirty() { "• " } else { "" };
        let title = format!("{mark}{file} — Petri Illustrator");
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

/// A 3×3 grid of arrows with `auto` in the middle, as in diagram editors.
fn label_picker(ui: &mut egui::Ui, value: &mut LabelPosition) {
    const CELL: egui::Vec2 = egui::Vec2::new(30.0, 22.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(2.0);
        for row in labels::PICKER {
            ui.horizontal(|ui| {
                for position in row {
                    let (rect, response) = ui.allocate_exact_size(CELL, egui::Sense::click());
                    if response.clicked() {
                        *value = position;
                    }
                    let selected = *value == position;
                    let visuals = ui.style().interact_selectable(&response, selected);
                    if selected || response.hovered() {
                        ui.painter()
                            .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
                    }
                    let color = visuals.fg_stroke.color;
                    match labels::direction(position) {
                        Some(dir) => draw_picker_arrow(ui.painter(), rect.center(), dir, color),
                        None => {
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "auto",
                                egui::TextStyle::Small.resolve(ui.style()),
                                color,
                            );
                        }
                    }
                    response.on_hover_text(labels::describe(position));
                }
            });
        }
    });
}

/// A short arrow from the cell's centre outwards, pointing along `dir`.
fn draw_picker_arrow(
    painter: &egui::Painter,
    center: egui::Pos2,
    dir: egui::Vec2,
    color: egui::Color32,
) {
    let dir = dir.normalized();
    let normal = dir.rot90();
    let tail = center - dir * 6.0;
    let tip = center + dir * 7.0;
    let base = tip - dir * 5.0;
    let stroke = egui::Stroke::new(1.5, color);
    painter.line_segment([tail, base], stroke);
    painter.add(egui::Shape::convex_polygon(
        vec![tip, base + normal * 3.5, base - normal * 3.5],
        color,
        egui::Stroke::NONE,
    ));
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }
        self.shortcuts(&ctx);
        if self.selection.is_some_and(|s| !s.exists(&self.net)) {
            self.selection = None;
        }

        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::right("properties")
            .resizable(true)
            .default_size(270.0)
            .show(ui, |ui| self.properties(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.canvas(ui));

        self.unsaved_dialog(&ctx);

        // One undo step per finished gesture: not while dragging or typing.
        let busy =
            self.drag.is_some() || ctx.egui_is_using_pointer() || ctx.egui_wants_keyboard_input();
        if self.mode == Mode::Edit && !busy {
            self.history.commit(&self.net);
        }
        self.update_title(&ctx);
    }
}
