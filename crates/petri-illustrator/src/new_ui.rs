//! The window that starts a new document: its name and what it is, a Petri net or a Petri-object
//! model. It also opens a file, as it is the first thing seen when the program starts.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, FontId, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use petri_core::{Net, View};

use crate::app::App;
use crate::i18n::tr;

/// What a new document is: the view it starts with. The others are added later, by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Net,
    Objects,
}

impl Kind {
    const ALL: [Self; 2] = [Self::Net, Self::Objects];

    pub(crate) fn view(self) -> View {
        match self {
            Self::Net => View::Net,
            Self::Objects => View::Objects,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Net => tr("Petri net"),
            Self::Objects => tr("Petri-object model"),
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Net => tr("Places, transitions and arcs in one drawing."),
            Self::Objects => tr("Petri objects joined by shared places, with templates."),
        }
    }
}

/// What the window asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewDocument {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    /// The name is to get the keyboard: when the window opens, and after a kind is chosen.
    focus: bool,
}

/// What was pressed in it.
enum Choice {
    Create,
    Cancel,
    Open(Option<PathBuf>),
}

const CARD: Vec2 = Vec2::new(202.0, 148.0);
const GAP: f32 = 12.0;
/// The widths of the two columns, and what is left on each side of the line between them.
const SIDE: f32 = 200.0;
const FORM: f32 = 2.0 * CARD.x + GAP;
const MIDDLE: f32 = 18.0;
const HEIGHT: f32 = 320.0;
/// The heights of a button and of a recent file.
pub(crate) const BUTTON: f32 = 32.0;
pub(crate) const BUTTON_SIZE: Vec2 = Vec2::new(100.0, BUTTON);
const ROW: f32 = 42.0;
/// The files offered below.
const RECENT: usize = 5;

/// An empty document with the one view of its kind.
pub(crate) fn document(name: &str, kind: Kind) -> Net {
    let mut net = Net::new(name.trim());
    net.view = kind.view();
    net.views = vec![kind.view()];
    net
}

impl App {
    /// Asks for the name and the kind of a new document.
    pub(crate) fn ask_new(&mut self) {
        self.new_document = Some(NewDocument {
            name: tr("Untitled").to_owned(),
            kind: Kind::Net,
            focus: true,
        });
    }

    pub(crate) fn new_window(&mut self, ctx: &egui::Context) {
        // The question about unsaved changes goes first.
        if self.asks_to_save() {
            return;
        }
        let Some(mut new) = self.new_document.take() else {
            return;
        };
        let mut choice = None;
        let frame = egui::Frame::popup(&ctx.global_style())
            .inner_margin(20)
            .corner_radius(12);
        egui::Modal::new(egui::Id::unique("new-document"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let size = Vec2::new(SIDE + 2.0 * MIDDLE + FORM, HEIGHT);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let left = Rect::from_min_size(rect.min, Vec2::new(SIDE, HEIGHT));
                let right = Rect::from_min_max(
                    Pos2::new(left.right() + 2.0 * MIDDLE, rect.top()),
                    rect.max,
                );
                ui.painter().vline(
                    left.right() + MIDDLE,
                    rect.y_range(),
                    ui.visuals().widgets.noninteractive.bg_stroke,
                );
                let column = |rect| egui::UiBuilder::new().max_rect(rect);
                ui.scope_builder(column(left), |ui| {
                    if let Some(path) = files(ui, left, self.recent()) {
                        choice = Some(Choice::Open(path));
                    }
                });
                ui.scope_builder(column(right), |ui| {
                    choice = form(ui, right, &mut new).or(choice.take());
                });
            });
        match choice {
            // The window stays until a document is there: a refused question leads back to it.
            None => self.new_document = Some(new),
            Some(Choice::Create) => self.request_new(ctx, new),
            Some(Choice::Open(path)) => {
                self.new_document = Some(new);
                self.request_open(ctx, path);
            }
            Some(Choice::Cancel) => {}
        }
    }
}

/// The left column: the files opened lately and a button to open another. What to open, if
/// something was pressed: a file, or one to pick.
fn files(ui: &mut egui::Ui, column: Rect, recent: &[PathBuf]) -> Option<Option<PathBuf>> {
    let mut open = None;
    title(ui, tr("Recent"));
    if recent.is_empty() {
        ui.label(RichText::new(tr("Files you open will be here.")).weak());
    }
    for path in recent.iter().take(RECENT) {
        if recent_row(ui, path).clicked() {
            open = Some(Some(path.clone()));
        }
    }
    let at = Rect::from_min_max(
        Pos2::new(column.left(), column.bottom() - BUTTON),
        column.max,
    );
    // Room for the icon before the text.
    let button = ui.put(at, egui::Button::new(format!("      {}", tr("Open file"))));
    let text = ui.painter().layout_no_wrap(
        format!("      {}", tr("Open file")),
        egui::TextStyle::Button.resolve(ui.style()),
        Color32::PLACEHOLDER,
    );
    let icon = Rect::from_center_size(
        Pos2::new(at.center().x - text.size().x / 2.0 + 7.0, at.center().y),
        Vec2::splat(16.0),
    );
    crate::icons::paint(
        ui.painter(),
        crate::icons::FOLDER,
        icon,
        ui.visuals().widgets.inactive.fg_stroke.color,
    );
    if button.clicked() {
        open = Some(None);
    }
    open
}

/// A file opened lately: its name over its folder, lit as a whole under the pointer.
fn recent_row(ui: &mut egui::Ui, path: &Path) -> egui::Response {
    let (name, folder) = named(path);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let visuals = ui.visuals();
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 6.0, visuals.widgets.hovered.weak_bg_fill);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let line = |text: String, size: f32, ink: Color32, y: f32| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(text, FontId::proportional(size), ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 16.0);
        let galley = ui.painter().layout_job(job);
        ui.painter()
            .galley(Pos2::new(rect.left() + 8.0, rect.top() + y), galley, ink);
    };
    line(name, 14.0, visuals.strong_text_color(), 4.0);
    line(folder, 11.5, visuals.weak_text_color(), 22.0);
    response.on_hover_text(path.display().to_string())
}

/// The name of the file at `path`, and the end of the way to it: its folder in the one above.
fn named(path: &Path) -> (String, String) {
    let text = |p: &std::ffi::OsStr| p.to_string_lossy().into_owned();
    let name = path
        .file_name()
        .map_or_else(|| path.display().to_string(), text);
    let folders: Vec<String> = (path.parent().into_iter().flat_map(Path::components))
        .filter_map(|c| match c {
            std::path::Component::Normal(c) => Some(text(c)),
            _ => None,
        })
        .collect();
    let end = &folders[folders.len().saturating_sub(2)..];
    (name, end.join(" / "))
}

/// The right column: what to start and its name.
fn form(ui: &mut egui::Ui, column: Rect, new: &mut NewDocument) -> Option<Choice> {
    let mut choice = None;
    title(ui, tr("New document"));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for kind in Kind::ALL {
            if card(ui, kind, new.kind == kind).clicked() {
                new.kind = kind;
                // The name is still what is typed next.
                new.focus = true;
            }
        }
    });
    ui.add_space(18.0);
    ui.label(RichText::new(tr("Name")).weak());
    ui.add_space(6.0);
    let field = egui::TextEdit::singleline(&mut new.name)
        .desired_width(f32::INFINITY)
        .margin(egui::Margin::symmetric(10, 7))
        .show(ui);
    if std::mem::take(&mut new.focus) {
        field.response.request_focus();
        // The name suggested gives way to the first letter typed.
        if new.name == tr("Untitled") {
            let mut state = field.state;
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(new.name.chars().count()),
            );
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), field.response.id);
        }
    }
    // The buttons in the bottom right corner, the main one last and filled.
    let named = !new.name.trim().is_empty();
    let row = Rect::from_min_max(
        Pos2::new(column.left(), column.bottom() - BUTTON),
        column.max,
    );
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().max_rect(row).layout(layout), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let create = main_button(ui, tr("Create"));
        if ui.add_enabled(named, create).clicked()
            || (named && ui.input(|i| i.key_pressed(Key::Enter)))
        {
            choice = Some(Choice::Create);
        }
        let cancel = ui.add(egui::Button::new(tr("Cancel")).min_size(BUTTON_SIZE));
        if cancel.clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
            choice = Some(Choice::Cancel);
        }
    });
    choice
}

/// The main button of a window: filled with the accent.
pub(crate) fn main_button(ui: &egui::Ui, text: &'static str) -> egui::Button<'static> {
    let visuals = ui.visuals();
    let text = RichText::new(text).color(visuals.extreme_bg_color).strong();
    egui::Button::new(text)
        .fill(visuals.selection.stroke.color)
        .min_size(BUTTON_SIZE)
}

/// The title of a column.
fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(18.0).strong());
    ui.add_space(14.0);
}

/// A kind to choose: a small drawing, its name and what it is.
fn card(ui: &mut egui::Ui, kind: Kind, chosen: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(CARD, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, kind.title())
    });
    let visuals = ui.visuals();
    let accent = visuals.selection.stroke.color;
    let (fill, border) = if chosen {
        (accent.gamma_multiply(0.1), Stroke::new(1.5, accent))
    } else if response.hovered() {
        (
            visuals.widgets.hovered.weak_bg_fill,
            visuals.widgets.noninteractive.bg_stroke,
        )
    } else {
        (
            Color32::TRANSPARENT,
            visuals.widgets.noninteractive.bg_stroke,
        )
    };
    let painter = ui.painter();
    painter.rect(rect, 8.0, fill, border, egui::StrokeKind::Inside);
    let ink = if chosen { accent } else { visuals.text_color() };
    let middle = Pos2::new(rect.center().x, rect.top() + 42.0);
    match kind {
        Kind::Net => draw_net(painter, middle, ink),
        Kind::Objects => {
            for side in [-1.0, 1.0] {
                let center = middle + Vec2::new(side * 48.0, 0.0);
                painter.rect_stroke(
                    Rect::from_center_size(center, Vec2::new(72.0, 40.0)),
                    4.0,
                    Stroke::new(1.0, ink.gamma_multiply(0.6)),
                    egui::StrokeKind::Middle,
                );
                draw_pair(painter, center, side, ink);
            }
            let half = Vec2::new(22.0, 0.0);
            painter.extend(egui::Shape::dashed_line(
                &[middle - half, middle + half],
                Stroke::new(1.5, ink),
                4.0,
                3.0,
            ));
        }
    }
    let text = |text: &str, size: f32, ink: Color32, y: f32| {
        let galley = painter.layout(
            text.to_owned(),
            FontId::proportional(size),
            ink,
            rect.width() - 28.0,
        );
        painter.galley(Pos2::new(rect.left() + 14.0, rect.top() + y), galley, ink);
    };
    text(kind.title(), 15.0, visuals.strong_text_color(), 80.0);
    text(kind.about(), 12.0, visuals.text_color(), 101.0);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

const RADIUS: f32 = 9.0;

fn draw_place(painter: &egui::Painter, at: Pos2, ink: Color32) {
    painter.circle_stroke(at, RADIUS, Stroke::new(1.5, ink));
}

fn draw_transition(painter: &egui::Painter, at: Pos2, ink: Color32) {
    painter.rect_filled(Rect::from_center_size(at, Vec2::new(5.0, 22.0)), 1.0, ink);
}

/// A place, a transition and a place, joined by arcs.
fn draw_net(painter: &egui::Painter, center: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    draw_place(painter, center - Vec2::new(50.0, 0.0), ink);
    draw_transition(painter, center, ink);
    draw_place(painter, center + Vec2::new(50.0, 0.0), ink);
    painter.arrow(center - Vec2::new(41.0, 0.0), Vec2::new(37.0, 0.0), stroke);
    painter.arrow(center + Vec2::new(3.0, 0.0), Vec2::new(37.0, 0.0), stroke);
}

/// The contents of an object: a transition, and a place on the side of the other object.
fn draw_pair(painter: &egui::Painter, center: Pos2, side: f32, ink: Color32) {
    let place = center - Vec2::new(side * 17.0, 0.0);
    let bar = center + Vec2::new(side * 20.0, 0.0);
    draw_place(painter, place, ink);
    draw_transition(painter, bar, ink);
    // Out of the first object into the shared place, and from it into the second.
    let (from, to) = if side < 0.0 {
        (bar + Vec2::new(3.0, 0.0), place - Vec2::new(RADIUS, 0.0))
    } else {
        (place + Vec2::new(RADIUS, 0.0), bar - Vec2::new(3.0, 0.0))
    };
    painter.arrow(from, to - from, Stroke::new(1.5, ink));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{self, add_place, add_transition, connect};

    fn frame(app: &mut App, ctx: &egui::Context, key: Option<Key>) {
        let input = egui::RawInput {
            events: key
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.new_window(ui.ctx()));
        output.textures_delta.clear();
    }

    #[test]
    fn a_new_document_has_the_name_and_the_one_view_of_its_kind() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.start(true);
        assert_eq!(app.net.views, [View::Net]);
        frame(&mut app, &ctx, None);
        let new = app.new_document.as_mut().unwrap();
        new.name = " Bank ".into();
        new.kind = Kind::Objects;
        frame(&mut app, &ctx, Some(Key::Enter));
        assert!(app.new_document.is_none());
        assert_eq!(app.net.name, "Bank");
        assert_eq!(
            (app.net.view, app.net.views.as_slice()),
            (View::Objects, &[View::Objects][..])
        );
        assert!(!app.unsaved());

        // Cancelled, the document stays; so it does with no name to give.
        app.ask_new();
        frame(&mut app, &ctx, Some(Key::Escape));
        assert!(app.new_document.is_none());
        app.ask_new();
        app.new_document.as_mut().unwrap().name = "  ".into();
        frame(&mut app, &ctx, Some(Key::Enter));
        assert!(app.new_document.is_some());
        assert_eq!(app.net.name, "Bank");
    }

    #[test]
    fn a_recent_file_is_told_by_its_name_and_folder() {
        let path: PathBuf = ["work", "library", "bank", "model.pnml"].iter().collect();
        let (name, folder) = named(&path);
        assert_eq!(
            (name.as_str(), folder.as_str()),
            ("model.pnml", "library / bank")
        );
        assert_eq!(named(Path::new("a.pnml")), ("a.pnml".into(), String::new()));
    }

    #[test]
    fn unsaved_changes_are_asked_about_before_a_new_document() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.start(false);
        assert!(app.new_document.is_none());
        add_place(&mut app.net, Pos2::ZERO);
        app.ask_new();
        frame(&mut app, &ctx, Some(Key::Enter));
        assert!(app.asks_to_save());
        assert_eq!(app.net.places.len(), 1);
    }

    #[test]
    fn a_petri_net_gets_objects_only_with_their_view() {
        let mut app = App::default();
        app.start(false);
        let p = add_place(&mut app.net, Pos2::ZERO);
        let t = add_transition(&mut app.net, Pos2::new(100.0, 0.0));
        connect(&mut app.net, p, t, "standard");
        connect(&mut app.net, t, p, "standard");
        app.selection = diagram::select_all(&app.net);
        app.make_object();
        assert!(app.net.objects.is_empty());
        assert!(!app.shows_objects());
        app.add_view(View::Objects);
        assert!(app.shows_objects());
        app.selection = diagram::select_all(&app.net);
        app.make_object();
        assert_eq!(app.net.objects.len(), 1);
        assert_eq!(app.net.views, [View::Net, View::Objects]);
    }
}
