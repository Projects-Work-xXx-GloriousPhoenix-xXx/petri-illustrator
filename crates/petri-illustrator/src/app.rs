//! Application state, menus, side panels and file handling.

use crate::i18n::{self, Language, tr, trf};
use std::path::{Path, PathBuf};

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText};
use petri_core::{
    ArcKindRegistry, Direction, LabelPosition, Marking, Net, ObjectId, Orientation, PlaceId,
    TransitionId,
};

use crate::canvas::{Drag, View};
use crate::diagram::{self, Node, Selection};
use crate::history::History;
use crate::labels;
use crate::properties_ui;
use crate::symbols_ui::bound_field;
use crate::tools_ui::{
    action_button, paint_arc, paint_object, paint_pause, paint_place, paint_reset, paint_run,
    paint_select, paint_step, paint_transition,
};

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
                "Click to select, Shift+click to add, drag empty space to select with a box. Drag selected nodes to move them; Del removes them.",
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
    Quit,
}

/// Said where Petri objects are asked for in a document that is only a Petri net.
pub(crate) fn no_objects() -> &'static str {
    tr("This is a Petri net: add the Objects view (＋ at the top) to make Petri objects")
}

/// Files in File → Open Recent.
const RECENT_LIMIT: usize = 10;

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
    /// The view of the net, while a template is shown.
    pub(crate) net_view: Option<View>,
    /// The net when a template was opened from it: on the way back, instances that grew with the
    /// template make room.
    before_template: Option<Net>,
    /// A change the program made to instances (a parameter value): not an edit to undo.
    pub(crate) expected: bool,
    /// The centre of the canvas, in diagram units, as last drawn.
    pub(crate) canvas_center: Option<egui::Pos2>,
    /// Templates kept between sessions, for any net.
    pub(crate) library: Vec<petri_core::Template>,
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
    /// The MCP server, for AI assistants; `None` until the window starts it.
    pub(crate) mcp: Option<crate::mcp::Server>,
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
    /// Whether the table of the copies of the selected object is open.
    pub(crate) copies_open: bool,
    pub(crate) sim: crate::simulate::SimPanel,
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
    /// Always show the links of reference places, not only of the selected or hovered ones.
    pub(crate) show_links: bool,
    /// How crossing lines are drawn.
    pub(crate) crossings: petri_core::CrossingStyle,
    /// How large the marks where they cross are.
    pub(crate) crossing_size: f32,
    /// The same where a link between objects is one of the lines.
    pub(crate) link_crossings: petri_core::CrossingStyle,
    pub(crate) link_crossing_size: f32,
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
            net_view: None,
            before_template: None,
            expected: false,
            canvas_center: None,
            library: Vec::new(),
            export: crate::export::Settings::default(),
            code: None,
            repeats: None,
            export_job: None,
            textbook: false,
            calls: std::collections::VecDeque::new(),
            mcp: None,
            mcp_help: false,
            help: None,
            start_minimized: false,
            mode: Mode::Edit,
            fired: 0,
            copies_open: false,
            sim: crate::simulate::SimPanel::default(),
            tree: None,
            view: View::default(),
            drag: None,
            arc_from: None,
            wheel: None,
            fit_requested: false,
            home_requested: false,
            show_zero_parameters: false,
            show_links: false,
            crossings: petri_core::CrossingStyle::default(),
            crossing_size: crate::links::MARK_SIZE,
            link_crossings: petri_core::CrossingStyle::default(),
            link_crossing_size: crate::links::MARK_SIZE,
            arc_colors_apart: false,
            status: None,
            theme: egui::ThemePreference::Light,
            pending: None,
            new_document: None,
            draft: None,
            recent: Vec::new(),
            allow_close: false,
            title: String::new(),
        }
    }
}

/// Whether `path` is a PNML file (by its extension); anything else is read as native JSON.
fn is_pnml(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pnml") || e.eq_ignore_ascii_case("xml"))
}

/// Storage key of the chosen theme.
pub(crate) const THEME_KEY: &str = "theme";
/// Storage key of the recent files.
pub(crate) const RECENT_KEY: &str = "recent-files";
/// Storage keys of view options.
pub(crate) const SHOW_ZERO_KEY: &str = "show-zero-parameters";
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
/// Storage key of the language of the interface.
pub(crate) const LANGUAGE_KEY: &str = "language";
/// The most copies of an object the panel gives (see [`petri_core::PetriObject::count`]).
const MOST_COPIES: u32 = 10_000;
/// The language of the captions in exported pictures, once chosen.
pub(crate) const EXPORT_LANGUAGE_KEY: &str = "export-language";
/// How crossing lines are drawn in exported pictures, once chosen.
pub(crate) const EXPORT_CROSSINGS_KEY: &str = "export-crossings";
pub(crate) const EXPORT_LINK_CROSSINGS_KEY: &str = "export-link-crossings";

/// What the mark of a place shared by the copies means.
pub(crate) fn shared_hint() -> &'static str {
    tr("One place for all the copies of an object ×N (a common \
    buffer, a common counter). Without it each copy has such a place of its own")
}

impl App {
    pub(crate) fn new(theme: egui::ThemePreference, recent: Vec<PathBuf>) -> Self {
        Self {
            theme,
            recent,
            ..Self::default()
        }
    }

    /// Puts `path` at the top of the recent files.
    fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT_LIMIT);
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

    /// Whether the net has unsaved changes. Which of its views is shown is not one.
    fn dirty(&self) -> bool {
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
        let whole = crate::views::whichever_shown;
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
            _ => self.net.clone(),
        }
    }

    /// Replaces the whole net, showing the same tab if it is still there.
    pub(crate) fn set_document(&mut self, document: Net) {
        match self.tab {
            Some(i) if i < document.templates.len() => {
                self.net = document.templates[i].net.clone();
                self.stash = Some(document);
            }
            _ => {
                if self.tab.take().is_some()
                    && let Some(view) = self.net_view.take()
                {
                    self.view = view;
                }
                self.stash = None;
                self.net = document;
            }
        }
        self.synced = self.net.clone();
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
                self.before_template = Some(document.clone());
                self.fit_requested = true;
            }
            (Some(_), None) => {
                if let Some(before) = self.before_template.take()
                    && before != document
                {
                    crate::views::make_room(&mut document, &before);
                }
                if let Some(view) = self.net_view.take() {
                    self.view = view;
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

    pub(crate) fn hint(&self) -> &'static str {
        match self.mode {
            Mode::Edit => self.tool.hint(),
            Mode::Play => tr("Click an enabled (green) transition to fire it."),
            Mode::Simulate => tr("Run or Step; transitions firing now are green."),
        }
    }

    // ---- files -------------------------------------------------------------------------

    /// Starts `net` as a new, unsaved net.
    pub(crate) fn load_new(&mut self, net: Net) {
        self.load(net, None);
    }

    fn load(&mut self, mut net: Net, path: Option<PathBuf>) {
        crate::templates::adopt_linked_copies(&mut net);
        crate::templates::derive_all(&mut net);
        if !net.objects.is_empty() {
            crate::views::mend_folded(&mut net);
        }
        crate::views::settle_views(&mut net);
        crate::templates::derive_all(&mut net);
        self.new_document = None;
        self.repeats = None;
        self.history = History::new(&net);
        self.synced = net.clone();
        self.tab = None;
        self.stash = None;
        self.net_view = None;
        self.before_template = None;
        self.saved = net.clone();
        self.changed.take();
        self.marking = net.initial_marking();
        self.net = net;
        self.path = path;
        self.selection.clear();
        self.drag = None;
        self.arc_from = None;
        self.mode = Mode::Edit;
        self.sim.reset();
        self.fit_requested = true;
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

    pub(crate) fn recent(&self) -> &[PathBuf] {
        &self.recent
    }

    /// Whether a question about saving is shown.
    pub(crate) fn asks_to_save(&self) -> bool {
        self.pending.is_some() || self.draft.is_some()
    }

    /// Whether a window waits for an answer: the keys are for it, not for the net.
    pub(crate) fn asks(&self) -> bool {
        self.asks_to_save() || self.new_document.is_some()
    }

    pub(crate) fn request_new(&mut self, ctx: &egui::Context, new: crate::new_ui::NewDocument) {
        self.request(ctx, Pending::New(new));
    }

    /// Opens `path`, or a file the user picks, after asking about unsaved changes.
    pub(crate) fn request_open(&mut self, ctx: &egui::Context, path: Option<PathBuf>) {
        self.request(ctx, path.map_or(Pending::Open, Pending::OpenPath));
    }

    fn new_net(&mut self, new: &crate::new_ui::NewDocument) {
        self.load(crate::new_ui::document(&new.name, new.kind), None);
        self.view = View::default();
        self.fit_requested = false;
        self.info(tr("New net."));
    }

    fn open(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(tr("Petri net"), &["pnml", "json"])
            .add_filter(tr("PNML (PetriObjModelPaint and others)"), &["pnml", "xml"])
            .add_filter("Petri Illustrator (JSON)", &["json"])
            .pick_file()
        else {
            return;
        };
        self.open_path(path);
    }

    /// Reads a net from `path` (PNML or native JSON, by its extension), with warnings.
    pub(crate) fn read_file(path: &Path) -> Result<(Net, Vec<String>), String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        if is_pnml(path) {
            petri_io::from_pnml(&text)
                .map(|i| (i.net, i.warnings))
                .map_err(|e| e.to_string())
        } else {
            petri_io::from_json(&text)
                .map(|net| (net, Vec::new()))
                .map_err(|e| e.to_string())
        }
    }

    /// Opens `path` in place of the net: warnings, or why it could not.
    pub(crate) fn open_file(&mut self, path: PathBuf) -> Result<Vec<String>, String> {
        let (net, mut warnings) = Self::read_file(&path)?;
        if let Err(e) = net.validate(&self.registry) {
            warnings.push(format!("the net is not valid: {e}"));
        }
        self.remember(&path);
        self.load(net, Some(path));
        Ok(warnings)
    }

    /// The file the net was opened from or saved to.
    pub(crate) fn file(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether the net differs from its file.
    pub(crate) fn unsaved(&self) -> bool {
        self.dirty()
    }

    fn open_path(&mut self, path: PathBuf) {
        let result = Self::read_file(&path);
        match result {
            Ok((net, warnings)) => {
                let invalid = net.validate(&self.registry).err();
                self.remember(&path);
                self.load(net, Some(path.clone()));
                match (invalid, warnings.as_slice()) {
                    (Some(e), _) => self.error(trf!(
                        "Opened {a}, but: {e}",
                        a = path.display(),
                        e = crate::i18n::problem(&e)
                    )),
                    (None, []) => self.info(trf!("Opened {a}.", a = path.display())),
                    (None, warnings) => {
                        self.info(trf!(
                            "Opened {a}. {b}",
                            a = path.display(),
                            b = warnings
                                .iter()
                                .map(crate::i18n::problem)
                                .collect::<Vec<_>>()
                                .join(" ")
                        ));
                    }
                }
            }
            Err(e) => {
                if !path.exists() {
                    // Moved or deleted: no use keeping it in the list.
                    self.recent.retain(|p| p != &path);
                }
                self.error(trf!(
                    "Could not open {a}: {e}",
                    a = path.display(),
                    e = crate::i18n::problem(&e)
                ));
            }
        }
    }

    /// Saves to the current file, asking for one if there is none. Returns whether it saved.
    pub(crate) fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(path) => self.write(path),
            None => self.save_as(),
        }
    }

    pub(crate) fn save_as(&mut self) -> bool {
        let document = self.document();
        let name = if document.name.trim().is_empty() {
            "net".to_owned()
        } else {
            document.name.trim().to_owned()
        };
        // The current file's format is offered first; for a new net, PNML, which keeps
        // everything and opens in PetriObjModelPaint too.
        let pnml = self.path.as_deref().is_none_or(is_pnml);
        let json = ("Petri Illustrator (JSON)", ["json"].as_slice());
        let xml = (
            tr("PNML (PetriObjModelPaint and others)"),
            ["pnml"].as_slice(),
        );
        let (first, second) = if pnml { (xml, json) } else { (json, xml) };
        let extension = first.1[0];
        let Some(path) = rfd::FileDialog::new()
            .add_filter(first.0, first.1)
            .add_filter(second.0, second.1)
            .set_file_name(format!("{name}.{extension}"))
            .save_file()
        else {
            return false;
        };
        self.write(path)
    }

    /// Saves the net to `path`, as PNML for a `.pnml` or `.xml` file, else as native JSON.
    pub(crate) fn save_file(&mut self, path: PathBuf) -> Result<(), String> {
        let document = self.document();
        let text = if is_pnml(&path) {
            Ok(petri_io::to_pnml(&document))
        } else {
            petri_io::to_json(&document).map_err(|e| e.to_string())
        };
        text.and_then(|text| std::fs::write(&path, text).map_err(|e| e.to_string()))?;
        self.saved = document;
        self.changed.take();
        self.remember(&path);
        self.path = Some(path);
        Ok(())
    }

    fn write(&mut self, path: PathBuf) -> bool {
        match self.save_file(path.clone()) {
            Ok(()) => {
                self.info(trf!("Saved {a}.", a = path.display()));
                true
            }
            Err(e) => {
                self.error(trf!(
                    "Could not save {a}: {e}",
                    a = path.display(),
                    e = crate::i18n::problem(&e)
                ));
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

    pub(crate) fn perform(&mut self, ctx: &egui::Context, action: Pending) {
        match action {
            Pending::New(new) => self.new_net(&new),
            Pending::Open => self.open(),
            Pending::OpenPath(path) => self.open_path(path),
            Pending::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    // ---- editing -------------------------------------------------------------------------

    fn undo(&mut self) {
        self.step_history(false);
    }

    fn redo(&mut self) {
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
    fn symbol_names(&self) -> Vec<String> {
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

    pub(crate) fn delete_selection(&mut self) {
        if self.mode != Mode::Edit {
            return;
        }
        let items = std::mem::take(&mut self.selection);
        let links: Vec<PlaceId> = (items.iter())
            .filter_map(|s| match *s {
                Selection::Link(p) => Some(p),
                _ => None,
            })
            .collect();
        if let Some(&p) = links.iter().find(|&&p| !self.may_unlink(p)) {
            let name = self.net.qualified_place_name(p);
            self.selection = items;
            self.error(trf!(
                "The link to {name} is made in the template: delete it there.",
                name
            ));
            return;
        }
        if let [p] = links[..] {
            self.info(trf!(
                "Link deleted: {name} is a place of its own now.",
                name = self.net.place_name(p).to_owned()
            ));
        }
        // Where an input is connected is the instance's own.
        self.expected |= !links.is_empty();
        diagram::delete_all(&mut self.net, &items);
    }

    /// Whether the link of reference place `p` can be taken apart here: not one inside an
    /// instance, which its template makes, but where an input of an instance is connected.
    fn may_unlink(&self, p: PlaceId) -> bool {
        crate::templates::may_unlink(&self.net, p)
    }

    /// Keeps instances what their templates say: after an edit of a template, its instances
    /// follow; an edit of an instance itself is undone. Keeps the selection.
    fn keep_consistent(&mut self) {
        if self.net == self.synced {
            return;
        }
        let expected = std::mem::take(&mut self.expected);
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

    /// Puts the selected nodes into a new Petri object and selects it.
    /// Lays out the selected nodes and objects, or the whole net with nothing selected.
    pub(crate) fn arrange(&mut self) {
        if self.mode != Mode::Edit {
            return;
        }
        let nodes = diagram::selected_nodes(&self.net, &self.selection);
        if crate::layout::arrange(&mut self.net, &nodes) {
            self.info(if nodes.is_empty() {
                tr("Net arranged (Ctrl+Z puts it back).")
            } else {
                tr("Selection arranged (Ctrl+Z puts it back).")
            });
            if nodes.is_empty() {
                self.fit_requested = true;
            }
        } else {
            self.info(tr("Already arranged."));
        }
    }

    pub(crate) fn make_object(&mut self) {
        if self.mode != Mode::Edit {
            return;
        }
        if !self.allows_objects() {
            self.info(no_objects());
            return;
        }
        // Selected objects go inside the new one whole (not those inside another selected one);
        // selected nodes outside them become its own.
        let net = &self.net;
        let picked: Vec<ObjectId> = self
            .selection
            .iter()
            .filter_map(|s| match *s {
                Selection::Object(o) if o.0 as usize >= net.objects.len() => None,
                Selection::Object(o) => Some(o),
                _ => None,
            })
            .collect();
        let objects: Vec<ObjectId> = picked
            .iter()
            .copied()
            .filter(|&o| !picked.iter().any(|&p| p != o && net.within(o, p)))
            .collect();
        let nodes: Vec<Node> = self
            .selection
            .iter()
            .filter_map(|s| match *s {
                Selection::Node(n) if n.exists(net) => Some(n),
                _ => None,
            })
            .filter(|n| {
                !n.object(net)
                    .is_some_and(|m| objects.iter().any(|&o| net.within(m, o)))
            })
            .collect();
        if nodes.is_empty() && objects.is_empty() {
            self.info(tr("Select the nodes or objects of the object first."));
            return;
        }
        // Only a finished net becomes an object; it may be changed freely after.
        let mut all = nodes.clone();
        for &o in &objects {
            all.extend(diagram::object_nodes(&self.net, o));
        }
        if let Some(problem) = self.unfinished_text(&all) {
            self.error(trf!(
                "Not a Petri object yet: {problem}.",
                problem = crate::i18n::problem(&problem)
            ));
            return;
        }
        let object = diagram::group(&mut self.net, &objects, &nodes);
        self.select(Some(Selection::Object(object)));
        let path = self.net.object_path(object);
        let parts = match (objects.len(), nodes.len()) {
            (0, n) => trf!("{n} nodes", n),
            (o, 0) => trf!("{o} objects", o),
            (o, n) => trf!("{o} objects and {n} nodes", o, n),
        };
        self.info(trf!(
            "{path} made of {parts}. Drag its name to move it; double-click the name to fold it.",
            path,
            parts
        ));
    }

    /// Whether Petri objects can be made here: a document that is only a Petri net has none until
    /// the view of the objects is added.
    pub(crate) fn allows_objects(&self) -> bool {
        self.tab.is_some() || self.net.has_view(petri_core::View::Objects)
    }

    /// Whether the tabs of the net and of its templates are over the canvas. The view of the net
    /// has none, but a template opened from it has, to go back by.
    fn shows_tabs(&self) -> bool {
        self.tab.is_some() || self.shows_objects() && !self.net.templates.is_empty()
    }

    /// Whether what is shown has Petri objects: the view of the net is one of nodes and arcs only.
    pub(crate) fn shows_objects(&self) -> bool {
        self.tab.is_some() || self.net.view != petri_core::View::Net
    }

    /// What keeps `nodes` from being a finished Petri object, as one sentence, or `None`.
    pub(crate) fn unfinished_text(&self, nodes: &[Node]) -> Option<String> {
        let problems = diagram::unfinished(&self.net, &self.registry, nodes);
        (!problems.is_empty()).then(|| problems.join("; "))
    }

    /// Selects just `item`, or nothing.
    pub(crate) fn select(&mut self, item: Option<Selection>) {
        self.selection = item.into_iter().collect();
    }

    /// Adds `item` to the selection, or removes it if it is already selected.
    pub(crate) fn toggle(&mut self, item: Selection) {
        if let Some(i) = self.selection.iter().position(|&s| s == item) {
            self.selection.remove(i);
        } else {
            self.selection.push(item);
        }
    }

    /// Adds items that are not selected yet.
    pub(crate) fn add_to_selection(&mut self, items: impl IntoIterator<Item = Selection>) {
        for item in items {
            if !self.selection.contains(&item) {
                self.selection.push(item);
            }
        }
    }

    pub(crate) fn is_selected(&self, item: Selection) -> bool {
        self.selection.contains(&item)
    }

    /// The selected item, if exactly one is selected.
    pub(crate) fn single(&self) -> Option<Selection> {
        match self.selection.as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    /// Turns the selected transitions between standing and lying.
    pub(crate) fn turn_selection(&mut self) {
        if self.mode != Mode::Edit {
            return;
        }
        let (view, made) = (self.net.view, self.net.views_made());
        for item in &self.selection {
            if let Selection::Node(Node::Transition(id)) = *item {
                let transition = &mut self.net.transitions[id.0 as usize];
                let turned = match transition.turn(view) {
                    Orientation::Vertical => Orientation::Horizontal,
                    Orientation::Horizontal => Orientation::Vertical,
                };
                transition.set_turn(view, &made, turned);
            }
        }
    }

    /// The selected arcs, if only arcs are selected: with nodes, the keys are about the nodes.
    fn only_arcs(&self) -> Vec<usize> {
        let arcs = self.selection.iter().map(|s| match s {
            Selection::Arc(i) => Some(*i),
            _ => None,
        });
        arcs.collect::<Option<_>>().unwrap_or_default()
    }

    /// R: the selected transitions turn, or, with only arcs selected, the arcs go the other way.
    pub(crate) fn turn_or_reverse(&mut self) {
        let arcs = self.only_arcs();
        if arcs.is_empty() {
            self.turn_selection();
            return;
        }
        if self.mode != Mode::Edit {
            return;
        }
        self.status = None;
        for arc in arcs {
            if self.locked_instance(Selection::Arc(arc)).is_some() {
                self.info(tr(
                    "It belongs to a template: open the template to change it",
                ));
            } else if !diagram::reverse(&mut self.net, arc) {
                self.info(tr("The reversed arc already exists."));
            }
        }
    }

    /// Plus and minus: one token more or less in the selected places or, with only arcs selected, one
    /// more or less in the weight of the arcs.
    pub(crate) fn step_selection(&mut self, up: bool) {
        if self.mode != Mode::Edit {
            return;
        }
        // A reference stands for its place, which holds the tokens; each place counts once.
        let mut places: Vec<petri_core::PlaceId> = (self.selection.iter())
            .filter_map(|s| match *s {
                Selection::Node(Node::Place(p)) => Some(self.net.resolve(p)),
                _ => None,
            })
            .collect();
        places.sort_unstable_by_key(|p| p.0);
        places.dedup();
        let places = (places.into_iter()).map(|p| Selection::Node(Node::Place(p)));
        let arcs = self.only_arcs().into_iter().map(Selection::Arc);
        let items: Vec<Selection> = places.chain(arcs).collect();
        if !items.is_empty() {
            self.status = None;
        }
        for item in items {
            if self.locked_instance(item).is_some() {
                self.info(tr(
                    "It belongs to a template: open the template to change it",
                ));
                continue;
            }
            let bound = match item {
                Selection::Node(Node::Place(p)) => {
                    let place = &mut self.net.places[p.0 as usize];
                    if place.tokens_symbol.is_none() {
                        let tokens = place.initial_tokens;
                        place.initial_tokens = if up {
                            tokens.saturating_add(1)
                        } else {
                            tokens.saturating_sub(1)
                        };
                    }
                    place.tokens_symbol.clone()
                }
                Selection::Arc(i) => {
                    let arc = &mut self.net.arcs[i];
                    if arc.weight_symbol.is_none() {
                        let signed = arc.direction == Direction::Input
                            && (self.registry.get(&arc.kind)).is_some_and(|k| k.signed_weight());
                        arc.weight = next_weight(arc.weight, up, signed);
                    }
                    arc.weight_symbol.clone()
                }
                _ => None,
            };
            if let Some(symbol) = bound {
                self.info(trf!(
                    "It takes the value of the parameter {symbol}: change it there",
                    symbol
                ));
            }
        }
    }

    pub(crate) fn set_mode(&mut self, mode: Mode) {
        if mode == self.mode {
            return;
        }
        if mode != Mode::Edit {
            self.open_tab(None);
            if let Err(e) = self.net.validate(&self.registry) {
                self.error(trf!("Cannot start: {e}", e = crate::i18n::problem(&e)));
                return;
            }
            self.sim.reset();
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
                self.info(trf!("Fired {name}.", name));
            }
            Err(e) => self.error(format!("{name}: {e}")),
        }
    }

    fn step(&mut self) {
        match self.enabled().first() {
            Some(&t) => self.fire(t),
            None => self.info(tr(
                "No transition is enabled: the net is dead in this marking.",
            )),
        }
    }

    // ---- frame -----------------------------------------------------------------------------

    fn shortcuts(&mut self, ctx: &egui::Context) {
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

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::MenuBar::new().ui(ui, |ui| {
            // Room around File, Edit and View, so that their highlight does not hug the word.
            ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
            ui.menu_button(tr("File"), |ui| {
                if shortcut_button(ui, tr("New…"), &SHORTCUT_NEW).clicked() {
                    self.ask_new();
                }
                if shortcut_button(ui, tr("Open…"), &SHORTCUT_OPEN).clicked() {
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
                if shortcut_button(ui, tr("Save as…"), &SHORTCUT_SAVE_AS).clicked() {
                    self.request_save(&ctx, true, None);
                }
                ui.separator();
                if ui
                    .button(tr("Export picture…"))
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
                let delete = ui.add_enabled(
                    editing && !self.selection.is_empty(),
                    egui::Button::new(tr("Delete")).shortcut_text("Del"),
                );
                if delete.clicked() {
                    self.delete_key();
                }
                let allowed = self.allows_objects();
                let mut group = ui
                    .add_enabled(
                        editing && allowed && !self.selection.is_empty(),
                        egui::Button::new(tr("Make Petri object")).shortcut_text("Ctrl+G"),
                    )
                    .on_hover_text(tr("Put the selected nodes into a new Petri object"));
                if !allowed {
                    group = group.on_disabled_hover_text(no_objects());
                }
                if group.clicked() {
                    self.make_object();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        editing && self.tab.is_none() && !self.selection.is_empty(),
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
                if self.allows_objects() {
                    let view = self.net.view;
                    if self.take_layout_button(ui, view) {
                        self.take_layout(view);
                        ui.close();
                    }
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
                // Findable in either language.
                ui.label(if i18n::language() == Language::English {
                    "Language"
                } else {
                    "Мова / Language"
                });
                for language in Language::ALL {
                    let chosen = i18n::language() == language;
                    if ui.radio(chosen, language.name()).clicked() {
                        i18n::set_language(language);
                    }
                }
            });
            ui.menu_button("MCP", |ui| self.mcp_menu(ui));
            ui.menu_button(tr("Help"), |ui| self.help_menu(ui));
        });
    }

    /// The drawings of the net that the user has made, each with its own layout, and a ＋ for
    /// each that can be added.
    fn view_switch(&mut self, ui: &mut egui::Ui) {
        use petri_core::View as Drawing;
        if self.tab.is_some() {
            return;
        }
        let made = self.net.views_made();
        let editing = self.mode == Mode::Edit;
        let mut add = None;
        let mut remove = None;
        let mut take = None;
        ui.separator();
        for (view, name, hint) in [
            (
                Drawing::Net,
                tr("Petri net"),
                tr("The net the model stands for: no objects, references drawn as their places"),
            ),
            (
                Drawing::Objects,
                tr("Objects"),
                tr("The Petri objects with their contents"),
            ),
            (
                Drawing::Folded,
                tr("Folded"),
                tr("The Petri objects folded into boxes"),
            ),
        ] {
            if made.contains(&view) {
                let label = ui
                    .selectable_label(self.net.view == view, name)
                    .on_hover_text(trf!("{hint}. Each view keeps its own layout.", hint));
                if label.clicked() {
                    self.show_view(view);
                }
                let removable = editing && crate::views::removable(&self.net, view);
                label.context_menu(|ui| {
                    if self.take_layout_button(ui, view) {
                        take = Some(view);
                        ui.close();
                    }
                    if ui
                        .add_enabled(removable, egui::Button::new(tr("Remove this view")))
                        .on_hover_text(tr(
                            "Its layout goes; the net stays as it is. Undo brings it back.",
                        ))
                        .on_disabled_hover_text(tr(
                            "A net has at least one view, and one with Petri objects or their \
                             folded view has the view of the objects",
                        ))
                        .clicked()
                    {
                        remove = Some(view);
                        ui.close();
                    }
                });
            } else if view != Drawing::Folded || made.contains(&Drawing::Objects) {
                // The boxes are those of objects: that view comes first.
                if crate::tools_ui::quiet_button(ui, editing, &format!("＋ {name}"))
                    .on_hover_text(trf!("Add this view. {hint}.", hint))
                    .clicked()
                {
                    add = Some(view);
                }
            }
        }
        if let Some(view) = add {
            self.add_view(view);
        }
        if let Some(view) = take {
            self.take_layout(view);
        }
        if let Some(view) = remove {
            crate::views::remove(&mut self.net, view);
            self.view_changed();
        }
    }

    /// The command that lays `view` out from another view; whether it was clicked.
    fn take_layout_button(&self, ui: &mut egui::Ui, view: petri_core::View) -> bool {
        use petri_core::View as Drawing;
        let (name, hint) = match view {
            Drawing::Folded => (
                tr("Take layout from Objects"),
                tr("The boxes lie as the objects do, in line and closer together."),
            ),
            Drawing::Objects => (
                tr("Take layout from Folded"),
                tr("Each object opens where its box is; all spread so that frames stay apart."),
            ),
            Drawing::Net => (
                tr("Take layout from Objects"),
                tr("Each object keeps its shape; the room between them goes."),
            ),
        };
        let can = self.mode == Mode::Edit && crate::view_layouts::can_take(&self.net, view);
        ui.add_enabled(can, egui::Button::new(name))
            .on_hover_text(trf!(
                "{hint} Lines bent by hand in this view are straightened. Undo puts it back.",
                hint
            ))
            .on_disabled_hover_text(tr(
                "In Edit, for a net with Petri objects that has both views",
            ))
            .clicked()
    }

    /// Lays `view` out from another view (see [`crate::view_layouts`]) and shows it.
    pub(crate) fn take_layout(&mut self, view: petri_core::View) {
        if self.mode != Mode::Edit || !crate::view_layouts::take(&mut self.net, view) {
            return;
        }
        self.view_changed();
        self.info(tr("Layout taken (Ctrl+Z puts it back)."));
    }

    /// Adds `view` to those the net has, and shows it.
    pub(crate) fn add_view(&mut self, view: petri_core::View) {
        crate::views::add(&mut self.net, view);
        self.view_changed();
    }

    /// Shows one of the three drawings of the net (see [`crate::views`]).
    pub(crate) fn show_view(&mut self, view: petri_core::View) {
        if self.net.view == view {
            return;
        }
        crate::views::show(&mut self.net, view);
        self.view_changed();
    }

    pub(crate) fn view_changed(&mut self) {
        self.status = None;
        self.link_drag.clear();
        crate::templates::derive_all(&mut self.net);
        crate::views::follow_references(&mut self.net);
        self.synced = self.net.clone();
        self.selection.clear();
        self.crossing = None;
        self.fit_requested = true;
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            self.mode_switch(ui);
            self.view_switch(ui);
            // In Edit the bar holds only the switch (the tools are in the rail): nothing to set
            // apart from it.
            if self.mode != Mode::Edit {
                ui.separator();
            }

            match self.mode {
                // The tools are in the rail beside the canvas.
                Mode::Edit => {}
                Mode::Play => {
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
                        self.marking = self.net.initial_marking();
                        self.fired = 0;
                        self.status = None;
                    }
                    ui.label(trf!("Fired: {fired}", fired = self.fired));
                }
                Mode::Simulate => {
                    self.sim.settings(ui);
                    ui.separator();
                    let running = self.sim.is_running();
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
        });
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| match self.mode {
            Mode::Edit if self.repeats.is_some() => self.repeats_panel(ui),
            Mode::Edit => self.edit_properties(ui),
            Mode::Play => self.play_properties(ui),
            Mode::Simulate => {
                if self.sim.condition(ui, &mut self.net) {
                    let result = self.sim.wind(&self.net, &self.registry);
                    self.report(result.map(|()| true));
                }
                self.sim.results(ui, &self.net);
            }
        });
    }

    fn edit_properties(&mut self, ui: &mut egui::Ui) {
        if self.tab.is_some() {
            self.template_header(ui);
        } else {
            let name = self.net.name.clone();
            properties_ui::header(ui, tr("Net"), &name, properties_ui::paint_net);
            properties_ui::group(ui, "net", tr("General"), |ui| {
                ui.label(tr("Name"));
                crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut self.net.name));
                ui.end_row();
            });
            crate::symbols_ui::parameters_section(ui, &mut self.net);
            self.object_priorities(ui);
        }
        ui.label(trf!(
            "{a} places, {b} transitions, {c} arcs",
            a = self.net.places.len(),
            b = self.net.transitions.len(),
            c = self.net.arcs.len()
        ));
        ui.separator();

        let Some(selection) = self.single() else {
            if self.crossing_panel(ui) {
                return;
            }
            if self.selection.is_empty() {
                ui.label(RichText::new(tr("Nothing selected.")).weak());
                ui.label(RichText::new(self.tool.hint()).weak());
            } else {
                self.group_properties(ui);
            }
            return;
        };
        if let Some(o) = self.locked_instance(selection) {
            self.instance_item(ui, selection, o);
            // In a template, a field of an instance inside it may be the template's parameter.
            if self.tab.is_some() {
                self.per_instance(ui, selection);
            }
            return;
        }
        let mut reverse = false;
        let in_objects = self.shows_objects();
        let delete = match selection {
            Selection::Node(Node::Place(id))
                if self.net.places[id.0 as usize].reference.is_some() =>
            {
                self.reference_properties(ui, id)
            }
            Selection::Node(Node::Place(id)) => {
                let objects = object_names(&self.net);
                let names = self.symbol_names();
                let view = self.net.view;
                let in_template = self.tab.is_some();
                let place = &mut self.net.places[id.0 as usize];
                properties_ui::header(ui, tr("Place"), &place.name, paint_place);
                properties_ui::group(ui, "place", tr("General"), |ui| {
                    ui.label(tr("Name"));
                    crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut place.name));
                    ui.end_row();
                    if in_objects {
                        ui.label(tr("Object"));
                        object_picker(ui, "place-object", &objects, &mut place.object);
                        ui.end_row();
                    }
                });
                properties_ui::group(ui, "place", tr("Tokens"), |ui| {
                    ui.label(tr("Initial tokens"));
                    let tokens = &mut place.initial_tokens;
                    bound_field(
                        ui,
                        "place-tokens",
                        &names,
                        &mut place.tokens_symbol,
                        false,
                        |ui| {
                            crate::tools_ui::number(
                                ui,
                                egui::DragValue::new(tokens)
                                    .speed(0.1)
                                    .range(0..=u64::MAX)
                                    .custom_parser(crate::numbers::parse_count),
                            )
                            .on_hover_text(tr(
                                "Any count; you can type 250k or 1.5M. On the canvas large counts \
                             are shown short: 1.5k, 100M.",
                            ));
                        },
                    );
                    ui.end_row();
                    if in_template || place.object.is_some() {
                        let hint = shared_hint();
                        ui.label(tr("Shared")).on_hover_text(hint);
                        crate::tools_ui::check(ui, &mut place.shared, tr("by all the copies"))
                            .on_hover_text(hint);
                        ui.end_row();
                    }
                });
                properties_ui::group(ui, "place", tr("Look"), |ui| {
                    ui.label(tr("Label")).on_hover_text(tr(
                        "Where the name is drawn; auto avoids arcs and other nodes",
                    ));
                    view_label_picker(ui, view, &mut place.label, &mut place.layouts);
                    ui.end_row();
                });
                self.node_position(ui, Node::Place(id));
                self.node_arc_colors(ui, Node::Place(id));
                self.node_link_colors(ui, id);
                ui.add_space(6.0);
                if in_objects {
                    self.reference_maker(ui, id);
                }
                ui.button(tr("Delete place"))
                    .on_hover_text(tr("Its reference places go with it"))
                    .clicked()
            }
            Selection::Object(o) => self.object_properties(ui, o),
            Selection::Link(r) => {
                self.link_properties(ui, r);
                false
            }
            Selection::Node(Node::Transition(id)) => {
                let objects = object_names(&self.net);
                let names = self.symbol_names();
                let (view, made) = (self.net.view, self.net.views_made());
                let transition = &mut self.net.transitions[id.0 as usize];
                properties_ui::header(ui, tr("Transition"), &transition.name, paint_transition);
                let symbols = &mut transition.symbols;
                properties_ui::group(ui, "transition", tr("General"), |ui| {
                    ui.label(tr("Name"));
                    crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut transition.name));
                    ui.end_row();
                    if in_objects {
                        ui.label(tr("Object"));
                        object_picker(ui, "transition-object", &objects, &mut transition.object);
                        ui.end_row();
                    }
                });
                properties_ui::group(ui, "transition", tr("Timing"), |ui| {
                    ui.label(tr("Delay"))
                        .on_hover_text(tr("How long a firing takes in the timed simulation"));
                    let delay = &mut transition.delay;
                    // Bound, the delay keeps its law and takes the parameter as its mean.
                    bound_field(ui, "t-delay", &names, &mut symbols.delay, true, |ui| {
                        crate::simulate::delay_editor(ui, delay);
                    });
                    ui.end_row();
                    ui.label(tr("Channels")).on_hover_text(tr(
                        "How many firings may be in progress at once in the timed simulation",
                    ));
                    let channels = &mut transition.channels;
                    bound_field(
                        ui,
                        "t-channels",
                        &names,
                        &mut symbols.channels,
                        false,
                        |ui| {
                            crate::simulate::channels_editor(ui, channels);
                        },
                    );
                    ui.end_row();
                });
                properties_ui::group(ui, "transition", tr("Choice"), |ui| {
                    ui.label(tr("Priority"))
                        .on_hover_text(tr("Static priority: higher fires first in a conflict"));
                    let priority = &mut transition.priority;
                    bound_field(
                        ui,
                        "t-priority",
                        &names,
                        &mut symbols.priority,
                        false,
                        |ui| {
                            crate::tools_ui::number(ui, egui::DragValue::new(priority).speed(0.1));
                        },
                    );
                    ui.end_row();
                    ui.label(tr("Probability")).on_hover_text(tr(
                        "Chance of being chosen among enabled transitions of the same \
                         priority, as in PetriObjModelPaint. 1 is an equal share; others are \
                         taken in proportion.",
                    ));
                    let probability = &mut transition.probability;
                    bound_field(
                        ui,
                        "t-probability",
                        &names,
                        &mut symbols.probability,
                        false,
                        |ui| {
                            crate::tools_ui::number(
                                ui,
                                egui::DragValue::new(probability)
                                    .speed(0.01)
                                    .range(0.0..=1.0)
                                    .max_decimals(4),
                            );
                        },
                    );
                    ui.end_row();
                });
                properties_ui::group(ui, "transition", tr("Look"), |ui| {
                    ui.label(tr("Label")).on_hover_text(tr(
                        "Where the name is drawn; auto avoids arcs and other nodes",
                    ));
                    view_label_picker(ui, view, &mut transition.label, &mut transition.layouts);
                    ui.end_row();
                    ui.label(tr("Orientation")).on_hover_text(tr(
                        "Standing or lying bar in this view (R turns the selected transition)",
                    ));
                    let was = transition.turn(view);
                    let mut turn = was;
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut turn, Orientation::Vertical, tr("Vertical"));
                        ui.selectable_value(&mut turn, Orientation::Horizontal, tr("Horizontal"));
                    });
                    if turn != was {
                        transition.set_turn(view, &made, turn);
                    }
                    ui.end_row();
                });
                self.node_position(ui, Node::Transition(id));
                self.node_arc_colors(ui, Node::Transition(id));
                ui.add_space(6.0);
                ui.button(tr("Delete transition")).clicked()
            }
            Selection::Arc(index) => {
                let mut delete_arc = false;
                let place = Node::Place(self.net.arcs[index].place)
                    .name(&self.net)
                    .to_owned();
                let transition = Node::Transition(self.net.arcs[index].transition)
                    .name(&self.net)
                    .to_owned();
                let kinds: Vec<&'static str> = self.registry.ids().collect();
                let names = self.symbol_names();
                let signed = self.net.arcs[index].direction == Direction::Input
                    && self
                        .registry
                        .get(&self.net.arcs[index].kind)
                        .is_some_and(|k| k.signed_weight());
                let arc = &mut self.net.arcs[index];
                let (from, to) = match arc.direction {
                    Direction::Input => (&place, &transition),
                    Direction::Output => (&transition, &place),
                };
                let back = ui.visuals().panel_fill;
                let shown_kind = arc.kind.clone();
                properties_ui::header(ui, tr("Arc"), &format!("{from} → {to}"), |p, r, ink| {
                    paint_arc(p, r, ink, &shown_kind, back);
                });
                self.bend_fields(ui);
                let arc = &mut self.net.arcs[index];
                properties_ui::group(ui, "arc", tr("Ends"), |ui| {
                    ui.label(tr("From"));
                    ui.label(from.as_str());
                    ui.end_row();
                    ui.label(tr("To"));
                    ui.label(to.as_str());
                    ui.end_row();
                });
                properties_ui::group(ui, "arc", tr("Tokens"), |ui| {
                    ui.label(tr("Weight"));
                    let before = arc.weight;
                    let range = if signed {
                        i64::MIN..=i64::MAX
                    } else {
                        1..=i64::MAX
                    };
                    let weight = &mut arc.weight;
                    bound_field(
                        ui,
                        "arc-weight",
                        &names,
                        &mut arc.weight_symbol,
                        false,
                        |ui| {
                            crate::tools_ui::number(
                                ui,
                                egui::DragValue::new(weight).speed(0.1).range(range),
                            )
                            .on_hover_text(if signed {
                                tr("Adds weight × tokens to the transition's priority; \
                                 negative lowers it. Zero is skipped.")
                            } else {
                                tr("Tokens needed (and, for a standard arc, taken).")
                            });
                        },
                    );
                    // Zero means nothing for a dynamic-priority arc: step over it.
                    if arc.weight == 0 {
                        arc.weight = if before > 0 { -1 } else { 1 };
                    }
                    ui.end_row();
                    ui.label(tr("Kind"));
                    match arc.direction {
                        Direction::Input => {
                            crate::tools_ui::field(ui, |ui| {
                                crate::tools_ui::dropdown("selected-arc-kind")
                                    .selected_text(crate::i18n::kind(&arc.kind))
                                    .show_ui(ui, |ui| {
                                        for kind in kinds {
                                            if arc_kind_option(ui, arc.kind == kind, kind) {
                                                kind.clone_into(&mut arc.kind);
                                            }
                                        }
                                    });
                            });
                        }
                        Direction::Output => {
                            ui.add_enabled_ui(false, |ui| {
                                crate::tools_ui::field(ui, |ui| {
                                    crate::tools_ui::dropdown("selected-arc-kind")
                                        .selected_text(crate::i18n::kind("standard"))
                                        .show_ui(ui, |_| {});
                                });
                            })
                            .response
                            .on_disabled_hover_text(tr(
                                "An output arc (transition → place) only puts tokens, so it is \
                                 always standard. Inhibitor and dynamic-priority arcs read a \
                                 place before firing: reverse the arc to choose its kind.",
                            ));
                        }
                    }
                    ui.end_row();
                });
                self.arc_color(ui, &[index]);
                ui.add_space(6.0);
                // A kind that counts tokens needs a positive weight.
                let arc = &mut self.net.arcs[index];
                let signed_now = arc.direction == Direction::Input
                    && self
                        .registry
                        .get(&arc.kind)
                        .is_some_and(|k| k.signed_weight());
                if !signed_now && arc.weight < 1 {
                    arc.weight = arc.weight.saturating_abs().max(1);
                }
                ui.horizontal(|ui| {
                    if ui
                        .button(tr("Reverse arc"))
                        .on_hover_text(tr(
                            "Turn place → transition into transition → place and back (R)",
                        ))
                        .clicked()
                    {
                        reverse = true;
                    }
                    if ui.button(tr("Delete arc")).clicked() {
                        delete_arc = true;
                    }
                });
                self.arc_line(ui, index);
                delete_arc
            }
        };
        if reverse && let Selection::Arc(index) = selection {
            if diagram::reverse(&mut self.net, index) {
                self.status = None;
            } else {
                self.info(tr("The reversed arc already exists."));
            }
        }
        if self.tab.is_some() {
            self.per_instance(ui, selection);
        }
        if delete {
            self.delete_selection();
        }
    }

    fn group_properties(&mut self, ui: &mut egui::Ui) {
        let count = |f: fn(&Selection) -> bool| self.selection.iter().filter(|s| f(s)).count();
        let places = count(|s| matches!(s, Selection::Node(Node::Place(_))));
        let transitions = count(|s| matches!(s, Selection::Node(Node::Transition(_))));
        let arcs = count(|s| matches!(s, Selection::Arc(_)));
        properties_ui::header(
            ui,
            tr("Selection"),
            &trf!(
                "{places} places, {transitions} transitions, {arcs} arcs",
                places,
                transitions,
                arcs
            ),
            paint_select,
        );
        ui.label(
            RichText::new(tr(
                "Drag one of them to move all. Ctrl+C copies, Ctrl+D duplicates.",
            ))
            .weak(),
        );
        if arcs > 0 {
            let arcs: Vec<usize> = (self.selection.iter())
                .filter_map(|s| match *s {
                    Selection::Arc(i) => Some(i),
                    _ => None,
                })
                .collect();
            self.arc_color(ui, &arcs);
            ui.add_space(6.0);
        }
        let links: Vec<PlaceId> = (self.selection.iter())
            .filter_map(|s| match *s {
                Selection::Link(p) => Some(p),
                _ => None,
            })
            .collect();
        self.link_color(ui, tr("Colour of links"), &links);
        ui.horizontal(|ui| {
            if transitions > 0 && ui.button(tr("Turn transitions")).clicked() {
                self.turn_selection();
            }
            if ui.button(tr("Delete selected")).clicked() {
                self.delete_selection();
            }
        });
        if places + transitions > 0
            && self.allows_objects()
            && ui
                .button(tr("Make Petri object"))
                .on_hover_text(tr("Put the selected nodes into a new object (Ctrl+G)"))
                .clicked()
        {
            self.make_object();
        }
        if transitions > 0
            && self.tab.is_none()
            && ui
                .button(tr("Find repeats"))
                .on_hover_text(crate::repeats_ui::find_hint())
                .clicked()
        {
            self.find_repeats();
        }
    }

    /// The priorities of all objects in one list, to set them against each other.
    fn object_priorities(&mut self, ui: &mut egui::Ui) {
        if self.net.objects.is_empty() {
            return;
        }
        let names = object_names(&self.net);
        ui.collapsing(tr("Object priorities"), |ui| {
            ui.label(
                RichText::new(tr(
                    "Of objects competing for a token the one with the higher priority goes \
                     first; between equal ones the transitions' own priorities decide.",
                ))
                .weak(),
            );
            egui::Grid::new("object-priorities")
                .num_columns(2)
                .show(ui, |ui| {
                    for (object, name) in self.net.objects.iter_mut().zip(names) {
                        ui.label(name);
                        crate::tools_ui::number(
                            ui,
                            egui::DragValue::new(&mut object.priority).speed(0.1),
                        );
                        ui.end_row();
                    }
                });
        });
    }

    /// What to do with the line of arc `index`: how to bend it, and a button to straighten it.
    pub(crate) fn arc_line(&mut self, ui: &mut egui::Ui, index: usize) {
        let Some(arc) = self.net.arcs.get(index) else {
            return;
        };
        let bent = !diagram::bends(&self.net, arc).is_empty();
        self.bend_list(ui, Selection::Arc(index));
        ui.add_space(6.0);
        if ui
            .add_enabled(bent, egui::Button::new(tr("Straighten")))
            .on_hover_text(tr("Take out all bends"))
            .clicked()
        {
            diagram::set_bends(&mut self.net, index, &[]);
        }
        ui.label(
            RichText::new(tr(
                "Drag the arc to bend it; drag a bend to move it, click it to type its place, Del \
                 takes it out.",
            ))
            .weak(),
        );
    }

    /// The panel of a link's line.
    fn link_properties(&mut self, ui: &mut egui::Ui, reference: PlaceId) {
        let Some(end) = self.net.link_end(reference) else {
            return;
        };
        let target = self.net.resolve(reference);
        let from = self.net.qualified_place_name(reference);
        properties_ui::header(ui, tr("Link"), &from, paint_place);
        self.bend_fields(ui);
        let mut to = end;
        // Every other place standing for the same one, and that place.
        let choices: Vec<(PlaceId, String)> = (0..self.net.places.len())
            .map(diagram::place_id)
            .filter(|&p| p != reference && self.net.resolve(p) == target)
            .map(|p| (p, self.net.qualified_place_name(p)))
            .collect();
        properties_ui::group(ui, "link", tr("General"), |ui| {
            ui.label(tr("Goes to")).on_hover_text(tr(
                "All these places are one place with one marking: choose which of them the line \
                 is drawn to. You can also drag the line's end there",
            ));
            crate::tools_ui::field(ui, |ui| {
                crate::tools_ui::dropdown("link-end")
                    .selected_text(self.net.qualified_place_name(end))
                    .show_ui(ui, |ui| {
                        for (p, name) in &choices {
                            ui.selectable_value(&mut to, *p, name);
                        }
                    });
            });
            ui.end_row();
        });
        if to != end
            && let Some(changed) = self.net.draw_link(reference, to)
        {
            self.select(Some(Selection::Link(changed)));
            return;
        }
        let may_unlink = self.may_unlink(reference);
        let mut delete = false;
        let view = self.net.view;
        self.link_color(ui, tr("Colour"), &[reference]);
        self.bend_list(ui, Selection::Link(reference));
        let route = self.net.places[reference.0 as usize].line.route_mut(view);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if (ui.add_enabled(!route.bends.is_empty(), egui::Button::new(tr("Straighten"))))
                .on_hover_text(tr("Take out all bends"))
                .clicked()
            {
                route.bends.clear();
            }
            let placed = route.from.is_some() || route.to.is_some();
            if (ui.add_enabled(placed, egui::Button::new(tr("Reset ends"))))
                .on_hover_text(tr("Let the program choose where the line leaves the boxes"))
                .clicked()
            {
                (route.from, route.to) = (None, None);
            }
            delete = (ui.add_enabled(may_unlink, egui::Button::new(tr("Delete link"))))
                .on_hover_text(tr(
                    "The two places are no longer one: the reference place becomes a place of its \
                     own, without tokens",
                ))
                .on_disabled_hover_text(tr("This link is made in the template: delete it there"))
                .clicked();
        });
        if delete {
            self.delete_selection();
            return;
        }
        ui.label(
            RichText::new(tr(
                "Drag the line to bend it; drag a bend to move it, double-click it to take it \
                 out. Drag an end along a folded object's box to give the line an output of its \
                 own.",
            ))
            .weak(),
        );
    }

    /// The panel of a reference place. Returns whether to delete it.
    fn reference_properties(&mut self, ui: &mut egui::Ui, id: PlaceId) -> bool {
        let original = self.net.resolve(id);
        let objects = object_names(&self.net);
        let original_name = self.net.qualified_place_name(original);
        let targets: Vec<(PlaceId, String)> = (0..self.net.places.len())
            .map(diagram::place_id)
            .filter(|&p| self.net.places[p.0 as usize].reference.is_none())
            .map(|p| (p, self.net.qualified_place_name(p)))
            .collect();
        let shown = self.net.place_name(id).to_owned();
        let its_name = self.net.place_name(original).to_owned();
        properties_ui::header(ui, tr("Reference place"), &shown, paint_place);
        let view = self.net.view;
        let place = &mut self.net.places[id.0 as usize];
        properties_ui::group(ui, "reference-place", tr("General"), |ui| {
            ui.label(tr("Name")).on_hover_text(tr(
                "What it is called in its object. Leave it empty to call it as the place it \
                 stands for",
            ));
            crate::tools_ui::field(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut place.name).hint_text(its_name.as_str()))
            });
            ui.end_row();
            ui.label(tr("Stands for")).on_hover_text(tr(
                "It shares the tokens of this place. In an instance of a template, each instance \
                 keeps its own choice of an outside place",
            ));
            crate::tools_ui::field(ui, |ui| {
                crate::tools_ui::dropdown("reference-original")
                    .selected_text(original_name)
                    .show_ui(ui, |ui| {
                        for (p, name) in &targets {
                            if ui
                                .selectable_label(place.reference == Some(*p), name)
                                .clicked()
                                && place.reference != Some(*p)
                            {
                                place.reference = Some(*p);
                                place.line = place.line.redrawn(None);
                            }
                        }
                    });
            });
            ui.end_row();
            ui.label(tr("Object"));
            object_picker(ui, "reference-object", &objects, &mut place.object);
            ui.end_row();
        });
        properties_ui::group(ui, "reference-place", tr("Look"), |ui| {
            ui.label(tr("Label")).on_hover_text(tr(
                "Where the name is drawn; auto avoids arcs and other nodes",
            ));
            view_label_picker(ui, view, &mut place.label, &mut place.layouts);
            ui.end_row();
        });
        self.node_arc_colors(ui, Node::Place(id));
        self.node_link_colors(ui, id);
        ui.label(
            RichText::new(tr(
                "Its tokens are those of the place it stands for: change them there.",
            ))
            .weak(),
        );
        let mut delete = false;
        ui.horizontal(|ui| {
            if ui.button(tr("Select the place")).clicked() {
                self.select(Some(Selection::Node(Node::Place(original))));
            }
            delete = ui.button(tr("Delete reference")).clicked();
        });
        delete
    }

    /// A button that adds a reference to `place` in another object.
    fn reference_maker(&mut self, ui: &mut egui::Ui, place: PlaceId) {
        let own = self.net.places[place.0 as usize].object;
        let others: Vec<(ObjectId, String)> = self
            .net
            .objects
            .iter()
            .enumerate()
            .map(|(i, o)| {
                (
                    ObjectId(u32::try_from(i).unwrap_or(u32::MAX)),
                    o.name.clone(),
                )
            })
            .filter(|(o, _)| Some(*o) != own)
            .collect();
        if others.is_empty() {
            return;
        }
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.label(tr("Use in")).on_hover_text(tr(
                "Adds a reference place to that object: it shares this place's tokens",
            ));
            crate::tools_ui::field(ui, |ui| {
                crate::tools_ui::dropdown("reference-target")
                    .selected_text(tr("another object…"))
                    .show_ui(ui, |ui| {
                        for (o, name) in &others {
                            if ui.selectable_label(false, name).clicked() {
                                chosen = Some(*o);
                            }
                        }
                    });
            });
        });
        if let Some(object) = chosen {
            let reference = diagram::add_reference(&mut self.net, place, Some(object));
            self.select(Some(Selection::Node(Node::Place(reference))));
            self.info(tr(
                "Reference place added: drag it where it belongs and draw its arcs.",
            ));
        }
    }

    /// The panel of a Petri object. Returns whether to delete it with its nodes.
    fn object_properties(&mut self, ui: &mut egui::Ui, o: ObjectId) -> bool {
        let members = diagram::members(&self.net, o);
        let inner = self.net.children(Some(o)).len();
        let mut parent = self.net.objects[o.0 as usize].parent;
        // It may lie in any object not inside it.
        let choices: Vec<(ObjectId, String)> = object_names(&self.net)
            .into_iter()
            .enumerate()
            .map(|(i, name)| (ObjectId(u32::try_from(i).unwrap_or(u32::MAX)), name))
            .filter(|&(id, _)| !self.net.within(id, o))
            .collect();
        let mut reset_size = false;
        let object = &mut self.net.objects[o.0 as usize];
        properties_ui::header(ui, tr("Petri object"), &object.name, paint_object);
        properties_ui::group(ui, "petri-object", tr("General"), |ui| {
            ui.label(tr("Name"));
            crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut object.name));
            ui.end_row();
            ui.label(tr("Inside")).on_hover_text(tr(
                "The object it lies in. Nesting groups objects; it does not change the firing \
                 rules: each object keeps its own priority",
            ));
            parent_picker(ui, &choices, &mut parent);
            ui.end_row();
            ui.label(tr("Count")).on_hover_text(tr(
                "How many of this object there are. A run has as many copies of it, each with \
                 its own tokens and random delays",
            ));
            crate::tools_ui::number(
                ui,
                egui::DragValue::new(&mut object.count)
                    .speed(0.1)
                    .range(1..=MOST_COPIES),
            );
            ui.end_row();
        });
        if object.count > 1 {
            self.copies_section(ui, o);
        }
        let object = &mut self.net.objects[o.0 as usize];
        properties_ui::group(ui, "petri-object", tr("Choice"), |ui| {
            ui.label(tr("Priority")).on_hover_text(tr(
                "When transitions of different objects compete for a token, the object with the \
                 higher priority goes first; then the transitions' own priorities decide",
            ));
            crate::tools_ui::number(ui, egui::DragValue::new(&mut object.priority).speed(0.1));
            ui.end_row();
        });
        properties_ui::group(ui, "petri-object", tr("Look"), |ui| {
            ui.label(tr("Folded"))
                .on_hover_text(tr("Draw it as one box (double-click its name to switch)"));
            crate::tools_ui::check(ui, &mut object.collapsed, "");
            ui.end_row();
            if object.collapsed {
                ui.label(tr("Box size")).on_hover_text(tr(
                    "Drag an edge or a corner of the selected box to stretch it. It gets no \
                     smaller than the names of its ports need",
                ));
                let own = object.folded_size.is_some();
                reset_size = (ui.add_enabled(own, egui::Button::new(tr("Automatic"))))
                    .on_hover_text(tr("Let the program choose the size of the box"))
                    .clicked();
                ui.end_row();
            }
        });
        self.net.objects[o.0 as usize].parent = parent;
        if reset_size {
            crate::links::reset_size(&mut self.net, o);
        }
        self.template_section(ui, o);
        let places = members
            .iter()
            .filter(|n| matches!(n, Node::Place(_)))
            .count();
        let inner = match inner {
            0 => String::new(),
            1 => tr(", 1 object inside").to_owned(),
            n => trf!(", {n} objects inside", n),
        };
        ui.label(
            RichText::new(trf!(
                "{places} places, {a} transitions{inner}",
                places,
                a = members.len() - places,
                inner
            ))
            .weak(),
        );
        let mut delete = false;
        ui.horizontal(|ui| {
            if ui
                .button(tr("Duplicate"))
                .on_hover_text(tr(
                    "A copy beside it; references to other objects' places stay",
                ))
                .clicked()
                && let Some(copy) =
                    diagram::duplicate_object(&mut self.net, o, egui::Vec2::new(0.0, 0.0))
            {
                self.place_copy_beside(&[o], copy);
                self.select(Some(Selection::Object(copy)));
            }
            if ui
                .button(tr("Ungroup"))
                .on_hover_text(tr(
                    "Remove the object but keep its nodes and the objects inside it, now in the \
                     object around it",
                ))
                .clicked()
            {
                let _ = self.net.remove_object(o);
                self.select(None);
            }
            delete = ui
                .button(tr("Delete"))
                .on_hover_text(tr(
                    "Delete the object with its nodes and the objects inside it",
                ))
                .clicked();
        });
        delete
    }

    /// Moves the nodes of object `copy`, lying on the first of `above`, below the lowest of
    /// `above`.
    fn place_copy_beside(&mut self, above: &[ObjectId], copy: ObjectId) {
        let frames = diagram::frames(&self.net);
        let Some(first) = above
            .first()
            .and_then(|o| frames.iter().find(|f| f.object == *o))
        else {
            return;
        };
        let bottom = frames
            .iter()
            .filter(|f| above.contains(&f.object) && f.object != copy)
            .map(|f| f.rect.max.y)
            .fold(first.rect.max.y, f32::max);
        let shift = bottom - first.rect.min.y + diagram::FRAME_TITLE + 20.0;
        let shift = egui::Vec2::new(0.0, (shift / 10.0).round() * 10.0);
        for node in diagram::members(&self.net, copy) {
            let p = node.position(&self.net);
            node.set_position(&mut self.net, p + shift);
        }
    }

    /// Shows how a simulation call went; `Ok(false)` means nothing was firing any more.
    fn report(&mut self, result: Result<bool, petri_sim::SimError>) {
        match result {
            Ok(true) => self.status = None,
            Ok(false) => self.info(tr(
                "Nothing is firing and nothing is enabled: the net is dead.",
            )),
            Err(e) => self.error(trf!(
                "Simulation stopped: {e}",
                e = crate::i18n::problem(&e)
            )),
        }
    }

    fn play_properties(&mut self, ui: &mut egui::Ui) {
        if self.net.objects.iter().any(|o| o.count > 1) {
            ui.label(
                RichText::new(tr(
                    "The token game plays one copy of each object; the simulation runs them all.",
                ))
                .weak(),
            );
        }
        ui.heading(tr("Marking"));
        egui::Grid::new("marking").striped(true).show(ui, |ui| {
            for (i, (place, tokens)) in self
                .net
                .places
                .iter()
                .zip(self.marking.as_slice())
                .enumerate()
            {
                if place.reference.is_some() {
                    continue;
                }
                ui.label(self.net.qualified_place_name(diagram::place_id(i)));
                ui.label(tokens.to_string());
                ui.end_row();
            }
        });
        ui.separator();
        ui.heading(tr("Enabled"));
        let enabled = self.enabled();
        if enabled.is_empty() {
            ui.label(RichText::new(tr("None: the net is dead.")).weak());
        }
        let mut fire = None;
        for (rank, &t) in enabled.iter().enumerate() {
            let transition = &self.net.transitions[t.0 as usize];
            let dynamic = self
                .net
                .dynamic_priority(t, &self.marking, &self.registry)
                .unwrap_or(0);
            let text = trf!(
                "{a}. {b}  (object {c}, dynamic {dynamic}, static {priority})",
                a = rank + 1,
                b = self.net.qualified_transition_name(t),
                c = self.net.object_priority(t),
                dynamic,
                priority = transition.priority
            );
            if ui
                .button(text)
                .on_hover_text(tr("Fire this transition"))
                .clicked()
            {
                fire = Some(t);
            }
        }
        if let Some(t) = fire {
            self.fire(t);
        }
        ui.label(
            RichText::new(tr(
                "Order: the object's priority, dynamic priority, then static priority.",
            ))
            .weak()
            .small(),
        );
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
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

    fn unsaved_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending.clone() else {
            return;
        };
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("unsaved")).show(ctx, |ui| {
            ui.heading(tr("Unsaved changes"));
            ui.label(trf!("Save the changes to “{name}”?", name = self.net.name));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Save")).clicked() {
                    choice = Some(true);
                }
                if ui.button(tr("Don't save")).clicked() {
                    choice = Some(false);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.pending = None;
                }
            });
        });
        if let Some(save) = choice {
            self.pending = None;
            if save {
                self.request_save(ctx, false, Some(action));
            } else {
                self.perform(ctx, action);
            }
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let file = self.path.as_ref().and_then(|p| p.file_name()).map_or_else(
            || {
                let name = self.stash.as_ref().unwrap_or(&self.net).name.trim();
                let name = if name.is_empty() {
                    tr("Untitled")
                } else {
                    name
                };
                name.to_owned()
            },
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

/// One entry of an arc-kind list: a small drawing of the arc, then its name. Returns whether it
/// was clicked.
pub(crate) fn arc_kind_option(ui: &mut egui::Ui, selected: bool, kind: &str) -> bool {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(64.0, 20.0), egui::Sense::hover());
        let from = rect.left_center() + egui::vec2(2.0, 0.0);
        let to = rect.right_center() - egui::vec2(2.0, 0.0);
        crate::canvas::draw_arc_line(
            ui.painter(),
            vec![from, to],
            egui::Vec2::X,
            kind,
            1,
            0.9,
            egui::Stroke::new(1.4, ui.visuals().text_color()),
            ui.visuals().window_fill,
        );
        ui.selectable_label(selected, crate::i18n::kind(kind))
            .clicked()
    })
    .inner
}

/// A 3×3 grid of arrows with `auto` in the middle, as in diagram editors.
/// Names of the net's objects, by id.
/// The objects' names with the objects around them: `Bank.Cashier 3`.
fn object_names(net: &Net) -> Vec<String> {
    (0..net.objects.len())
        .map(|i| net.object_path(ObjectId(u32::try_from(i).unwrap_or(u32::MAX))))
        .collect()
}

/// Choice of the object an object lies in: none, or one of `choices`.
fn parent_picker(ui: &mut egui::Ui, choices: &[(ObjectId, String)], value: &mut Option<ObjectId>) {
    let top = tr("none (top level)");
    let current = value
        .and_then(|p| choices.iter().find(|(id, _)| *id == p))
        .map_or(top, |(_, name)| name.as_str());
    crate::tools_ui::field(ui, |ui| {
        crate::tools_ui::dropdown("object-parent")
            .selected_text(current)
            .show_ui(ui, |ui| {
                ui.selectable_value(value, None, top);
                for (id, name) in choices {
                    ui.selectable_value(value, Some(*id), name);
                }
            });
    });
}

/// The weight one step from `weight`: never zero, and at least 1 unless it may be negative.
fn next_weight(weight: i64, up: bool, signed: bool) -> i64 {
    let step = if up { 1 } else { -1 };
    match weight.saturating_add(step) {
        0 if signed => step,
        next if signed => next,
        next => next.max(1),
    }
}

/// Choice of the object a node belongs to.
fn object_picker(ui: &mut egui::Ui, salt: &str, objects: &[String], value: &mut Option<ObjectId>) {
    let current = value
        .and_then(|o| objects.get(o.0 as usize))
        .map_or(tr("none"), String::as_str);
    crate::tools_ui::field(ui, |ui| {
        crate::tools_ui::dropdown(salt)
            .selected_text(current)
            .show_ui(ui, |ui| {
                ui.selectable_value(value, None, tr("none"));
                for (i, name) in objects.iter().enumerate() {
                    let id = ObjectId(u32::try_from(i).unwrap_or(u32::MAX));
                    ui.selectable_value(value, Some(id), name);
                }
            });
    });
}

/// Picks where a node's name is drawn in `view`: that of the net has its own.
fn view_label_picker(
    ui: &mut egui::Ui,
    view: petri_core::View,
    shared: &mut LabelPosition,
    layouts: &mut petri_core::Layouts,
) {
    if view == petri_core::View::Net {
        let mut own = layouts.net_label.unwrap_or(*shared);
        label_picker(ui, &mut own);
        layouts.net_label = (own != *shared).then_some(own);
    } else {
        label_picker(ui, shared);
    }
}

pub(crate) fn label_picker(ui: &mut egui::Ui, value: &mut LabelPosition) {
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
                        Some(dir) => {
                            let (icon, quarters) = picker_arrow(dir);
                            let square = egui::Rect::from_center_size(
                                rect.center(),
                                egui::Vec2::splat(16.0),
                            );
                            crate::icons::paint_turned(ui.painter(), icon, square, color, quarters);
                        }
                        None => {
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "A",
                                egui::FontId::proportional(13.0),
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

/// The arrow icon for a label direction (a unit step: -1, 0 or 1 on each axis) and how many
/// quarter turns clockwise it takes: the straight arrow points up, the diagonal one up and right.
fn picker_arrow(dir: egui::Vec2) -> (crate::icons::Icon, usize) {
    let diagonal = dir.x != 0.0 && dir.y != 0.0;
    let icon = if diagonal {
        crate::icons::ARROW_DIAGONAL
    } else {
        crate::icons::ARROW
    };
    // Clockwise from up (or up and right): up, right, down, left.
    #[expect(clippy::cast_possible_truncation, reason = "-1, 0 or 1")]
    let step = (
        dir.x.signum() as i8 * i8::from(dir.x != 0.0),
        dir.y.signum() as i8 * i8::from(dir.y != 0.0),
    );
    let quarters = match step {
        (0 | 1, -1) => 0,
        (1, 0 | 1) => 1,
        (0 | -1, 1) => 2,
        _ => 3,
    };
    (icon, quarters)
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

impl App {
    /// The window with the net: menus, panels and the canvas.
    fn net_screen(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        if self.mode == Mode::Edit {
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
        if self.shows_objects() {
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
        if let Some(language) = self.export.language {
            eframe::set_value(storage, EXPORT_LANGUAGE_KEY, &language.code());
        }
        if let Some(crossings) = self.export.crossings {
            eframe::set_value(storage, EXPORT_CROSSINGS_KEY, &crossings.id());
        }
        eframe::set_value(storage, CROSSINGS_KEY, &self.crossings.id());
        eframe::set_value(storage, CROSSING_SIZE_KEY, &self.crossing_size);
        if let Some(crossings) = self.export.link_crossings {
            eframe::set_value(storage, EXPORT_LINK_CROSSINGS_KEY, &crossings.id());
        }
        eframe::set_value(storage, LINK_CROSSINGS_KEY, &self.link_crossings.id());
        eframe::set_value(storage, LINK_CROSSING_SIZE_KEY, &self.link_crossing_size);
        eframe::set_value(storage, RECENT_KEY, &self.recent);
        eframe::set_value(storage, SHOW_ZERO_KEY, &self.show_zero_parameters);
        eframe::set_value(storage, SHOW_LINKS_KEY, &self.show_links);
        eframe::set_value(storage, EXACT_MOVES_KEY, &self.sim.exact_moves);
        if let Ok(json) = serde_json::to_string(&self.library) {
            eframe::set_value(storage, LIBRARY_KEY, &json);
        }
    }

    /// Runs before each frame, and alone, without `ui`, while the window is minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.before_frame(ctx);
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

        self.new_window(&ctx);
        self.unsaved_dialog(&ctx);
        self.draft_window(&ctx);
        self.copies_window(&ctx);
        self.export_window(&ctx);
        self.code_window(&ctx);
        self.mcp_window(&ctx);
        self.help_window(&ctx);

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

#[cfg(test)]
mod picker_tests {
    use super::*;

    #[test]
    fn the_view_of_the_net_has_no_tabs_of_templates() {
        use petri_core::View;
        let mut app = super::App::default();
        app.net.views = vec![View::Net, View::Objects];
        app.net.view = View::Objects;
        app.net.templates.push(petri_core::Template {
            name: "T".to_owned(),
            ..petri_core::Template::default()
        });
        assert!(app.shows_objects() && app.shows_tabs());
        app.show_view(View::Net);
        assert!(!app.shows_objects() && !app.shows_tabs());
        // A template opened from there: back by the tab of the net.
        app.open_tab(Some(0));
        assert!(app.shows_objects() && app.shows_tabs());
        app.open_tab(None);
        assert_eq!(app.net.view, View::Net);
        assert!(!app.shows_tabs());
    }

    #[test]
    fn every_label_direction_gets_its_arrow_turned_its_way() {
        use LabelPosition as L;
        let expected = [
            (L::North, false, 0),
            (L::NorthEast, true, 0),
            (L::East, false, 1),
            (L::SouthEast, true, 1),
            (L::South, false, 2),
            (L::SouthWest, true, 2),
            (L::West, false, 3),
            (L::NorthWest, true, 3),
        ];
        for (position, diagonal, quarters) in expected {
            let dir = labels::direction(position).unwrap();
            let (icon, turns) = picker_arrow(dir);
            let wanted = if diagonal {
                crate::icons::ARROW_DIAGONAL
            } else {
                crate::icons::ARROW
            };
            assert!(icon == wanted, "{position:?}");
            assert_eq!(turns, quarters, "{position:?}");
        }
    }
}

#[cfg(test)]
mod mode_key_tests {
    use super::*;

    fn press(app: &mut App, ctx: &egui::Context, key: Key) {
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::SHIFT,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.shortcuts(ui.ctx()));
        output.textures_delta.clear();
    }

    #[test]
    fn shift_and_a_mode_letter_switch_the_mode() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        press(&mut app, &ctx, Key::S);
        assert_eq!(app.mode, Mode::Simulate);
        press(&mut app, &ctx, Key::T);
        assert_eq!(app.mode, Mode::Play);
        assert_eq!(app.tool, Tool::Select, "Shift+T is not the Transition tool");
        press(&mut app, &ctx, Key::E);
        assert_eq!(app.mode, Mode::Edit);
    }
}
