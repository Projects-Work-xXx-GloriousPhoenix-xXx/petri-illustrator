//! Application state, menus, side panels and file handling.

mod arc_panel;
mod document;
mod files;
mod frame;
mod group_panel;
mod menu;
mod node_panel;
mod object_panel;
mod pickers;
mod play;
mod selection;
mod view_switch;

#[cfg(test)]
mod picker_tests;
#[cfg(test)]
mod view_rule_tests;

#[cfg(test)]
mod mode_key_tests;

use crate::canvas::{Drag, View};
use crate::diagram::{Node, Selection};
use crate::history::History;
use crate::i18n::{tr, trf};
use eframe::egui;
use eframe::egui::{Key, KeyboardShortcut, Modifiers, RichText};
use petri_core::{ArcKindRegistry, Marking, Net, PlaceId};
use std::path::PathBuf;

pub(crate) use object_panel::shared_hint;
pub(crate) use pickers::{arc_kind_option, label_picker};
pub(crate) use view_switch::only_shown;

/// The keys of the modes: Shift and the mode's first letter.
pub(crate) const MODE_SHORTCUTS: [(Mode, KeyboardShortcut); 3] = [
    (Mode::Edit, KeyboardShortcut::new(Modifiers::SHIFT, Key::E)),
    (Mode::Play, KeyboardShortcut::new(Modifiers::SHIFT, Key::T)),
    (
        Mode::Simulate,
        KeyboardShortcut::new(Modifiers::SHIFT, Key::S),
    ),
];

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
            Self::Select => tr("Select"),
            Self::Place => tr("Place"),
            Self::Transition => tr("Transition"),
            Self::Arc => tr("Arc"),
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

    pub(crate) fn hint(self) -> &'static str {
        match self {
            Self::Select => tr(
                "Click to select, Ctrl+click to add, drag empty space to select with a box. Drag selected nodes to move them; Del removes them.",
            ),
            Self::Place => tr("Click on empty space to add a place."),
            Self::Transition => tr("Click on empty space to add a transition."),
            Self::Arc => {
                tr("Drag from a place to a transition (or back), or click one and then the other.")
            }
        }
    }
}

/// Editing the net, playing the token game on it, or running it in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Edit,
    Play,
    Simulate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pending {
    /// Start this document.
    New(crate::new_ui::NewDocument),
    Open,
    /// Open this file (from the recent list).
    OpenPath(PathBuf),
    /// Open the net of the results of a series that are not of this one.
    NetOfRuns,
    Quit,
}

/// Said where Petri objects are asked for in a document that is only a Petri net.
pub(crate) fn no_objects() -> &'static str {
    tr("This is a Petri net: add the Objects view (＋ at the top) to make Petri objects")
}

#[derive(Debug)]
pub(crate) struct Status {
    pub(crate) text: String,
    pub(crate) error: bool,
    /// When it was given: a message gives way to the tool's hint after a while.
    pub(crate) since: std::time::Instant,
}

/// How long a message stays in the status bar.
const STATUS_TIME: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Debug)]
pub(crate) struct App {
    pub(crate) net: Net,
    pub(crate) registry: ArcKindRegistry,
    path: Option<PathBuf>,
    saved: Net,
    /// How many documents were opened or begun, to tell when it is another one.
    loaded: u64,
    /// Whether a document had unsaved changes, when last asked.
    changed: std::cell::RefCell<Option<(Net, bool)>>,
    history: History,

    pub(crate) tool: Tool,
    pub(crate) arc_kind: &'static str,
    /// Selected nodes and arcs.
    pub(crate) selection: Vec<Selection>,
    /// Nodes being dragged, with where each started.
    pub(crate) moving: Vec<(Node, egui::Pos2)>,
    /// The parts of links\' lines being dragged (see [`crate::canvas::Drag::Link`]).
    pub(crate) link_drag: Vec<(PlaceId, crate::links::Handle)>,
    /// The bend last chosen, and the arc or link whose line it is of (see `selected_bend`).
    pub(crate) bend: Option<(Selection, usize)>,
    /// Whether the bends of other lines at the same point go along with one whose place is typed.
    pub(crate) bends_together: bool,
    /// The crossing last chosen (see `selected_crossing`).
    pub(crate) crossing: Option<crate::crossings_ui::CrossingKey>,
    /// What the canvas showed when last made consistent with the templates.
    pub(crate) synced: Net,
    /// The template shown on the canvas (its index), or `None` for the net.
    pub(crate) tab: Option<usize>,
    /// The net, while a template is shown: `net` is then the template's own net.
    pub(crate) stash: Option<Net>,
    /// Where the nodes come from while the copies of objects ×N are drawn: `net` is then made from
    /// the document in `stash` (see [`crate::net_copies`]).
    pub(crate) copies_from: Option<crate::net_copies::Origins>,
    /// The view of the net, while a template is shown.
    pub(crate) net_view: Option<View>,
    /// The net when a template was opened from it: on the way back, instances that grew with the
    /// template make room.
    before_template: Option<Net>,
    /// A change the program made to instances (a parameter value): not an edit to undo.
    pub(crate) expected: bool,
    /// The centre of the canvas, in diagram units, as last drawn.
    pub(crate) canvas_center: Option<egui::Pos2>,
    /// Where the labels of nodes were last drawn.
    pub(crate) labels: std::cell::RefCell<crate::labels::Kept>,
    /// Templates kept between sessions, for any net.
    pub(crate) library: Vec<petri_core::Template>,
    pub(crate) library_windows: crate::library::Windows,
    pub(crate) updates: crate::update::Updates,
    /// The export window.
    pub(crate) export: crate::export::Settings,
    /// The window with code, when it is open.
    pub(crate) code: Option<crate::code::Shown>,
    /// The parts of the net that repeat, while the user chooses which become objects.
    pub(crate) repeats: Option<crate::repeats_ui::Repeats>,
    /// An export writing its files.
    pub(crate) export_job: Option<crate::export::Job>,
    /// Drawing a picture in the style of the coursework figures.
    pub(crate) textbook: bool,
    /// Tool calls of AI assistants that wait for the next frame.
    pub(crate) calls: std::collections::VecDeque<crate::mcp::Call>,
    /// The tool at work for an AI assistant, beside the window.
    pub(crate) away: Option<crate::mcp_tools::Away>,
    /// Set when nobody waits for what this one computes (see [`crate::mcp_tools::Away`]).
    pub(crate) given_up: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The MCP server, for AI assistants; `None` until the window starts it, and while it is off.
    pub(crate) mcp: Option<crate::mcp::Server>,
    pub(crate) mcp_settings: crate::mcp::settings::Settings,
    /// The window telling how to connect an AI assistant.
    pub(crate) mcp_help: bool,
    /// The help window open, if any.
    pub(crate) help: Option<crate::help_ui::Help>,
    /// Minimize the window once it is shown (opened for an AI assistant).
    pub(crate) start_minimized: bool,
    pub(crate) mode: Mode,
    /// Marking during the token game.
    pub(crate) marking: Marking,
    pub(crate) fired: u64,
    /// The markings before each firing by hand, for steps back.
    pub(crate) past: Vec<petri_core::Marking>,
    /// Whether the table of the copies of the selected object is open.
    pub(crate) copies_open: bool,
    pub(crate) sim: crate::simulate::SimPanel,
    /// The window of a series of runs.
    pub(crate) series: crate::series_ui::SeriesWindow,
    /// The window with the distribution of a time of tokens, while it is open.
    pub(crate) distribution: Option<crate::token_times_ui::Distribution>,
    /// The reachability tree, while it takes the window.
    pub(crate) tree: Option<crate::tree_ui::TreeScreen>,

    pub(crate) view: View,
    pub(crate) drag: Option<Drag>,
    /// First end of an arc drawn by two clicks.
    pub(crate) arc_from: Option<Node>,
    /// The wheel of arc kinds while `A` is held (see [`crate::arc_wheel`]).
    pub(crate) wheel: Option<crate::arc_wheel::Wheel>,
    pub(crate) fit_requested: bool,
    /// The origin of the grid is to be put in the middle of the canvas.
    pub(crate) home_requested: bool,
    /// Show zero delays and priorities under transitions too.
    pub(crate) show_zero_parameters: bool,
    /// Fields bound to a parameter of the model are written by its name, not its value.
    pub(crate) parameter_names: bool,
    /// Always show the links of reference places, not only of the selected or hovered ones.
    pub(crate) show_links: bool,
    /// Coloured tokens are offered though the net has none yet.
    pub(crate) colours_on: bool,
    /// The question whether to give up the colours of the net is open.
    pub(crate) colours_off_asked: bool,
    /// How crossing lines are drawn.
    pub(crate) crossings: petri_core::CrossingStyle,
    /// How large the marks where they cross are.
    pub(crate) crossing_size: f32,
    /// The same where a link between objects is one of the lines.
    pub(crate) link_crossings: petri_core::CrossingStyle,
    pub(crate) link_crossing_size: f32,
    /// The names of the colours of tokens are drawn beside their dots: only while exporting.
    pub(crate) colour_names: bool,
    /// The colours of the arcs into and out of a node are chosen each on its own.
    pub(crate) arc_colors_apart: bool,

    pub(crate) status: Option<Status>,
    theme: egui::ThemePreference,
    pending: Option<Pending>,
    /// The window asking what new document to start.
    pub(crate) new_document: Option<crate::new_ui::NewDocument>,
    /// The question about saving a model with nodes in no Petri object.
    pub(crate) draft: Option<crate::save_ui::Draft>,
    /// Files opened or saved lately, newest first.
    recent: Vec<PathBuf>,
    allow_close: bool,
    /// Unsaved work kept outside its file.
    pub(crate) recovery: crate::recovery::Recovery,
    pub(crate) keeping: crate::series_ui::Keeping,
    title: String,
}

impl Default for App {
    fn default() -> Self {
        // Both a net and objects can be drawn in it; the window starts with a document of its own.
        let mut net = Net::new("Untitled");
        net.views = vec![petri_core::View::Objects];
        Self {
            registry: ArcKindRegistry::with_builtins(),
            path: None,
            saved: net.clone(),
            loaded: 0,
            changed: std::cell::RefCell::default(),
            history: History::new(&net),
            marking: net.initial_marking(),
            net,
            tool: Tool::Select,
            arc_kind: "standard",
            selection: Vec::new(),
            moving: Vec::new(),
            link_drag: Vec::new(),
            bend: None,
            bends_together: true,
            crossing: None,
            synced: Net::default(),
            tab: None,
            stash: None,
            copies_from: None,
            net_view: None,
            before_template: None,
            expected: false,
            canvas_center: None,
            labels: std::cell::RefCell::default(),
            library: Vec::new(),
            library_windows: crate::library::Windows::default(),
            updates: crate::update::Updates::default(),
            export: crate::export::Settings::default(),
            code: None,
            repeats: None,
            export_job: None,
            textbook: false,
            calls: std::collections::VecDeque::new(),
            away: None,
            given_up: std::sync::Arc::default(),
            mcp: None,
            mcp_settings: crate::mcp::settings::Settings::default(),
            mcp_help: false,
            help: None,
            start_minimized: false,
            mode: Mode::Edit,
            fired: 0,
            past: Vec::new(),
            copies_open: false,
            sim: crate::simulate::SimPanel::default(),
            distribution: None,
            series: crate::series_ui::SeriesWindow::default(),
            tree: None,
            view: View::default(),
            drag: None,
            arc_from: None,
            wheel: None,
            fit_requested: false,
            home_requested: false,
            show_zero_parameters: false,
            parameter_names: false,
            show_links: false,
            colours_on: false,
            colours_off_asked: false,
            crossings: petri_core::CrossingStyle::default(),
            crossing_size: crate::links::MARK_SIZE,
            link_crossings: petri_core::CrossingStyle::default(),
            link_crossing_size: crate::links::MARK_SIZE,
            colour_names: false,
            arc_colors_apart: false,
            status: None,
            theme: egui::ThemePreference::Light,
            pending: None,
            new_document: None,
            draft: None,
            recent: Vec::new(),
            allow_close: false,
            recovery: crate::recovery::Recovery::default(),
            keeping: crate::series_ui::Keeping::default(),
            title: String::new(),
        }
    }
}

/// Storage key of the chosen theme.
pub(crate) const THEME_KEY: &str = "theme";

/// Storage key of how large numbers of tokens are written.
pub(crate) const NOTATION_KEY: &str = "token-notation";

/// Storage key of the colours of maps.
pub(crate) const MAP_COLOURS_KEY: &str = "map-colours";

/// Storage key of the recent files.
pub(crate) const RECENT_KEY: &str = "recent-files";

/// Storage keys of view options.
pub(crate) const SHOW_ZERO_KEY: &str = "show-zero-parameters";
/// Key of [`App::parameter_names`] in the app's storage.
pub(crate) const PARAMETER_NAMES_KEY: &str = "parameter-names";

pub(crate) const SHOW_LINKS_KEY: &str = "show-links";

pub(crate) const CROSSINGS_KEY: &str = "crossings";

/// How large the marks of crossings are.
pub(crate) const CROSSING_SIZE_KEY: &str = "crossing-size";

/// The same of crossings with links.
pub(crate) const LINK_CROSSINGS_KEY: &str = "link-crossings";

pub(crate) const LINK_CROSSING_SIZE_KEY: &str = "link-crossing-size";

pub(crate) const EXACT_MOVES_KEY: &str = "exact-token-moves";

/// Storage key of the template library (JSON text).
pub(crate) const LIBRARY_KEY: &str = "template-library";
pub(crate) const UPDATES_KEY: &str = "check-for-updates";

/// Storage key of the language of the interface.
pub(crate) const LANGUAGE_KEY: &str = "language";

/// The language of the captions in exported pictures, once chosen.
pub(crate) const EXPORT_LANGUAGE_KEY: &str = "export-language";

/// How crossing lines are drawn in exported pictures, once chosen.
pub(crate) const EXPORT_CROSSINGS_KEY: &str = "export-crossings";

pub(crate) const EXPORT_LINK_CROSSINGS_KEY: &str = "export-link-crossings";

/// How large the marks of crossings of arcs and of links are there, once chosen.
pub(crate) const EXPORT_MARK_SIZES_KEY: &str = "export-crossing-sizes";

impl App {
    pub(crate) fn new(theme: egui::ThemePreference, recent: Vec<PathBuf>) -> Self {
        Self {
            theme,
            recent,
            ..Self::default()
        }
    }

    pub(crate) fn info(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            error: false,
            since: std::time::Instant::now(),
        });
    }

    pub(crate) fn error(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            error: true,
            since: std::time::Instant::now(),
        });
    }

    pub(crate) fn hint(&self) -> &'static str {
        match self.mode {
            Mode::Edit => self.tool_hint(),
            Mode::Play => tr("Click an enabled (green) transition to fire it."),
            Mode::Simulate => tr("Run or Forward; transitions firing now are green."),
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        match self.away.as_ref().map(crate::mcp_tools::Away::takes_long) {
            Some(Ok(tool)) => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0));
                    ui.label(trf!("AI assistant is working: {tool}", tool));
                });
                return;
            }
            Some(Err(left)) => ui.ctx().request_repaint_after(left),
            None => {}
        }
        // A message stays a while (an error until the next action), then the hint is back.
        let shown = self.status.as_ref().filter(|s| {
            let fresh = s.since.elapsed() < STATUS_TIME;
            if fresh && !s.error {
                ui.ctx()
                    .request_repaint_after(STATUS_TIME - s.since.elapsed());
            }
            s.error || fresh
        });
        ui.horizontal(|ui| match shown {
            Some(status) if status.error => {
                ui.colored_label(ui.visuals().error_fg_color, &status.text);
            }
            Some(status) => {
                ui.label(&status.text);
            }
            None => {
                ui.label(RichText::new(self.hint()).weak());
            }
        });
    }
}
