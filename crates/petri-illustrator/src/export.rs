//! Pictures of the net as SVG and PNG files.
//!
//! A picture is drawn by the same code as the canvas, onto a layer of its own; the shapes it
//! leaves there are written as SVG. A PNG is that SVG rasterized.

use crate::i18n::{Language, in_language, language, tr, trf};
use petri_core::CrossingStyle;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use eframe::epaint::{ColorMode, TextShape};

/// Space around the drawing, in pixels at scale 1.
const MARGIN: f32 = 16.0;

/// A drawing ready to be written: its shapes start at the origin.
#[derive(Debug)]
pub(crate) struct Picture {
    /// What it shows: part of the file name.
    pub(crate) name: String,
    pub(crate) size: Vec2,
    pub(crate) shapes: Vec<Shape>,
    /// Text written as SVG text, so that it keeps its alignment in any font.
    pub(crate) texts: Vec<Text>,
    /// In the style of the coursework figures (their font).
    pub(crate) textbook: bool,
    /// How far the shapes were moved to start at the margin.
    offset: Vec2,
    /// What it is a picture of: where it goes among several.
    pub(crate) group: Group,
}

/// Kinds of picture: each kind has its folder when several are exported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    /// The Petri net, in the folder itself.
    Net,
    /// The Petri-object model, in the folder itself.
    Model,
    /// The Petri-object model with its objects folded, in the folder itself.
    Folded,
    /// The scheme of links between the objects, in the folder itself.
    Scheme,
    /// A Petri object, in `objects/`.
    Object,
    /// A template, in `templates/`.
    Template,
}

impl Group {
    fn folder(self) -> Option<&'static str> {
        match self {
            Self::Net | Self::Model | Self::Folded | Self::Scheme => None,
            Self::Object => Some("objects"),
            Self::Template => Some("templates"),
        }
    }
}

/// Which point of a text its position is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Anchor {
    Start,
    Middle,
    End,
}

/// A line of text, at its baseline.
#[derive(Debug, Clone)]
pub(crate) struct Text {
    pub(crate) at: Pos2,
    pub(crate) text: String,
    pub(crate) size: f32,
    pub(crate) anchor: Anchor,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) color: Color32,
    /// More text right after it, smaller and in its own colour (an object's template after its
    /// name): one line whatever font draws it.
    pub(crate) suffix: Option<(String, f32, Color32)>,
}

impl Text {
    pub(crate) fn new(at: Pos2, text: impl Into<String>, size: f32, anchor: Anchor) -> Self {
        Self {
            at,
            text: text.into(),
            size,
            anchor,
            bold: false,
            italic: false,
            color: Color32::BLACK,
            suffix: None,
        }
    }

    /// About how wide it is: DejaVu Sans is some 0.6 of its size a letter.
    fn width(&self) -> f32 {
        let letters = |text: &str| text.chars().count() as f32;
        let own = letters(&self.text) * self.size * if self.bold { 0.66 } else { 0.6 };
        own + self
            .suffix
            .as_ref()
            .map_or(0.0, |(text, size, _)| (letters(text) + 1.0) * size * 0.6)
    }

    /// The box it takes, about.
    fn bounds(&self) -> Rect {
        let width = self.width();
        let left = match self.anchor {
            Anchor::Start => self.at.x,
            Anchor::Middle => self.at.x - width / 2.0,
            Anchor::End => self.at.x - width,
        };
        Rect::from_min_max(
            Pos2::new(left, self.at.y - self.size * 0.95),
            Pos2::new(left + width, self.at.y + self.size * 0.25),
        )
    }
}

impl Picture {
    /// The shapes `draw` paints, cut to `crop` if given (else to all of them), with a margin.
    pub(crate) fn capture(
        ctx: &egui::Context,
        name: impl Into<String>,
        crop: Option<Rect>,
        draw: impl FnOnce(&egui::Painter),
    ) -> Option<Self> {
        let layer = egui::LayerId::new(egui::Order::Background, egui::Id::unique("export"));
        let painter = egui::Painter::new(ctx.clone(), layer, Rect::EVERYTHING);
        draw(&painter);
        let shapes: Vec<Shape> = ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            let shapes = list.all_entries().map(|c| c.shape.clone()).collect();
            *list = egui::layers::PaintList::default();
            shapes
        });
        let mut shapes: Vec<Shape> = match crop {
            Some(crop) => shapes
                .into_iter()
                .filter(|s| s.visual_bounding_rect().intersects(crop))
                .collect(),
            None => shapes,
        };
        let bounds = match crop {
            Some(crop) => crop,
            None => shapes
                .iter()
                .map(Shape::visual_bounding_rect)
                .fold(Rect::NOTHING, |a, b| a.union(b)),
        };
        if !bounds.is_positive() || shapes.is_empty() {
            return None;
        }
        let shift = Vec2::splat(MARGIN) - bounds.min.to_vec2();
        for shape in &mut shapes {
            shape.translate(shift);
        }
        Some(Self {
            name: name.into(),
            size: bounds.size() + Vec2::splat(2.0 * MARGIN),
            shapes,
            texts: Vec::new(),
            textbook: false,
            offset: shift,
            group: Group::Net,
        })
    }

    pub(crate) fn in_group(mut self, group: Group) -> Self {
        self.group = group;
        self
    }

    /// Moves everything so that the shapes and the texts start at the margin, and sizes the
    /// picture to hold them: a label above the topmost node is above the shapes.
    fn fit(&mut self) {
        let mut bounds = Rect::from_min_max(
            Pos2::new(MARGIN, MARGIN),
            (self.size - Vec2::splat(MARGIN)).to_pos2(),
        );
        for text in &self.texts {
            bounds = bounds.union(text.bounds());
        }
        let shift = Vec2::splat(MARGIN) - bounds.min.to_vec2();
        for shape in &mut self.shapes {
            shape.translate(shift);
        }
        for text in &mut self.texts {
            text.at += shift;
        }
        self.offset += shift;
        self.size = bounds.size() + Vec2::splat(2.0 * MARGIN);
    }

    /// Adds `texts`, in the coordinates the shapes were drawn in; the picture grows to hold them.
    pub(crate) fn with_texts(mut self, texts: Vec<Text>, textbook: bool) -> Self {
        self.textbook = textbook;
        for mut text in texts {
            text.at += self.offset;
            self.texts.push(text);
        }
        self.fit();
        self
    }

    /// Puts `lines` above the drawing: a bold title, then grey lines.
    pub(crate) fn with_header(mut self, lines: &[String]) -> Self {
        if lines.is_empty() {
            return self;
        }
        let height = 14.0 + 16.0 + 14.0 * (lines.len() - 1) as f32;
        let down = Vec2::new(0.0, height);
        for shape in &mut self.shapes {
            shape.translate(down);
        }
        for text in &mut self.texts {
            text.at += down;
        }
        for (k, line) in lines.iter().enumerate() {
            let title = k == 0;
            let mut text = Text::new(
                Pos2::new(
                    MARGIN,
                    MARGIN + 13.0 + 14.0 * k as f32 + if title { 0.0 } else { 3.0 },
                ),
                line.clone(),
                if title { 13.0 } else { 10.5 },
                Anchor::Start,
            );
            text.bold = title;
            if !title {
                text.color = Color32::from_gray(0x44);
            }
            self.size.x = self.size.x.max(text.width() + 2.0 * MARGIN);
            self.texts.push(text);
        }
        self.size.y += height;
        self
    }

    fn font_family(&self) -> &'static str {
        if self.textbook {
            "DejaVu Sans, Verdana, sans-serif"
        } else {
            "Ubuntu Light, Ubuntu, sans-serif"
        }
    }

    /// The picture as an SVG document; `background` fills it unless transparent.
    pub(crate) fn svg(&self, background: Option<Color32>) -> String {
        let (w, h) = (self.size.x.ceil(), self.size.y.ceil());
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
             viewBox=\"0 0 {w} {h}\" font-family=\"{}\">\n",
            self.font_family()
        );
        if let Some(color) = background {
            out.push_str(&format!(
                "<rect width=\"100%\" height=\"100%\"{}/>\n",
                paint("fill", color)
            ));
        }
        for shape in &self.shapes {
            write_shape(&mut out, shape, !self.textbook);
        }
        for text in &self.texts {
            write_text(&mut out, text, self.textbook);
        }
        out.push_str("</svg>\n");
        out
    }

    /// The picture as a PNG, `scale` times its size.
    pub(crate) fn png(&self, background: Option<Color32>, scale: f32) -> Result<Vec<u8>, String> {
        let svg = self.svg(background);
        let fonts = resvg::usvg::FontdbResolver::new(|| egui_fonts().clone());
        let resolvers = resvg::usvg::Resolvers {
            font: &fonts,
            ..resvg::usvg::Resolvers::default()
        };
        let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default(), &resolvers)
            .map_err(|e| e.to_string())?;
        let width = (self.size.x * scale).ceil() as u32;
        let height = (self.size.y * scale).ceil() as u32;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(width.max(1), height.max(1))
            .ok_or("the picture is too large")?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        pixmap.encode_png().map_err(|e| e.to_string())
    }
}

/// The fonts egui draws with, so that a PNG looks like the canvas, and those of the system
/// (DejaVu Sans of the figures, if it is there).
/// Loaded once: the system has hundreds.
fn egui_fonts() -> &'static std::sync::Arc<resvg::usvg::fontdb::Database> {
    static FONTS: std::sync::OnceLock<std::sync::Arc<resvg::usvg::fontdb::Database>> =
        std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        for data in egui::FontDefinitions::default().font_data.values() {
            db.load_font_data(data.font.as_ref().as_ref().to_vec());
        }
        db.set_sans_serif_family("Ubuntu");
        std::sync::Arc::new(db)
    })
}

/// ` fill="#rrggbb" fill-opacity="…"` for `color`, or ` fill="none"`.
fn paint(attribute: &str, color: Color32) -> String {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    if a == 0 {
        return format!(" {attribute}=\"none\"");
    }
    let mut text = format!(" {attribute}=\"#{r:02x}{g:02x}{b:02x}\"");
    if a < 255 {
        text.push_str(&format!(
            " {attribute}-opacity=\"{:.3}\"",
            f32::from(a) / 255.0
        ));
    }
    text
}

fn stroke(stroke: Stroke) -> String {
    if stroke.is_empty() {
        return " stroke=\"none\"".to_owned();
    }
    format!(
        "{} stroke-width=\"{}\"",
        paint("stroke", stroke.color),
        stroke.width
    )
}

fn points(points: &[Pos2]) -> String {
    points
        .iter()
        .map(|p| format!("{:.2},{:.2}", p.x, p.y))
        .collect::<Vec<_>>()
        .join(" ")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn write_shape(out: &mut String, shape: &Shape, light: bool) {
    match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                write_shape(out, shape, light);
            }
        }
        Shape::Circle(c) => out.push_str(&format!(
            "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\"{}{}/>\n",
            c.center.x,
            c.center.y,
            c.radius,
            paint("fill", c.fill),
            stroke(c.stroke)
        )),
        Shape::LineSegment { points: [a, b], stroke: s } => out.push_str(&format!(
            "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\"{} stroke-linecap=\"round\"/>\n",
            a.x,
            a.y,
            b.x,
            b.y,
            stroke(*s)
        )),
        Shape::Path(path) => {
            let color = match path.stroke.color {
                ColorMode::Solid(c) => c,
                ColorMode::UV(_) => Color32::BLACK,
            };
            let s = Stroke::new(path.stroke.width, color);
            let tag = if path.closed { "polygon" } else { "polyline" };
            let fill = if path.closed {
                paint("fill", path.fill)
            } else {
                " fill=\"none\"".to_owned()
            };
            out.push_str(&format!(
                "<{tag} points=\"{}\"{fill}{} stroke-linejoin=\"round\"/>\n",
                points(&path.points),
                stroke(s)
            ));
        }
        Shape::Rect(r) => {
            let rect = match r.stroke_kind {
                StrokeKind::Inside => r.rect.shrink(r.stroke.width / 2.0),
                StrokeKind::Middle => r.rect,
                StrokeKind::Outside => r.rect.expand(r.stroke.width / 2.0),
            };
            out.push_str(&format!(
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{}\"{}{}/>\n",
                rect.min.x,
                rect.min.y,
                rect.width(),
                rect.height(),
                r.corner_radius.nw,
                paint("fill", r.fill),
                stroke(r.stroke)
            ));
        }
        Shape::Text(text) => write_galley(out, text, light),
        _ => {}
    }
}

fn write_text(out: &mut String, text: &Text, textbook: bool) {
    let anchor = match text.anchor {
        Anchor::Start => "start",
        Anchor::Middle => "middle",
        Anchor::End => "end",
    };
    // DejaVu Sans is wider than the font the text was measured in: a little smaller.
    let size = if textbook {
        text.size * 0.92
    } else {
        text.size
    };
    let weight = match (text.bold, textbook) {
        (true, _) => "bold",
        (false, true) => "normal",
        (false, false) => "300",
    };
    out.push_str(&format!(
        "<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{size:.2}\" font-weight=\"{weight}\"{} \
         text-anchor=\"{anchor}\"{} xml:space=\"preserve\">{}</text>\n",
        text.at.x,
        text.at.y,
        if text.italic {
            " font-style=\"italic\""
        } else {
            ""
        },
        paint("fill", text.color),
        escape(&text.text)
    ));
    if let Some((suffix, size, color)) = &text.suffix {
        let size = if textbook { size * 0.92 } else { *size };
        // Into the text element, after its own text.
        let at = out.len() - "</text>\n".len();
        out.insert_str(
            at,
            &format!(
                "<tspan dx=\"{:.2}\" font-size=\"{size:.2}\" font-weight=\"{}\" \
                 font-style=\"normal\"{}>{}</tspan>",
                size * 0.6,
                if textbook { "normal" } else { "300" },
                paint("fill", *color),
                escape(suffix)
            ),
        );
    }
}

/// Each row of the text at its baseline, in the size and colour it was laid out with.
fn write_galley(out: &mut String, text: &TextShape, light: bool) {
    let job = &text.galley.job;
    let format = job.sections.first().map(|s| &s.format);
    let size = format.map_or(13.0, |f| f.font_id.size);
    let color = text.override_text_color.unwrap_or_else(|| {
        format
            .map(|f| f.color)
            .filter(|c| *c != Color32::PLACEHOLDER)
            .unwrap_or(text.fallback_color)
    });
    for placed in &text.galley.rows {
        let Some(first) = placed.row.glyphs.first() else {
            continue;
        };
        let line: String = placed.row.glyphs.iter().map(|g| g.chr).collect();
        let at = text.pos + placed.pos.to_vec2() + first.pos.to_vec2();
        out.push_str(&format!(
            "<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{size}\" font-weight=\"{}\"{} \
             xml:space=\"preserve\">{}</text>\n",
            at.x,
            at.y,
            if light { "300" } else { "normal" },
            paint("fill", color),
            escape(&line)
        ));
    }
}

/// What to export, and how: the settings of the export window.
#[derive(Debug, Clone)]
pub(crate) struct Settings {
    pub(crate) open: bool,
    /// As the coursework figures; otherwise as the canvas.
    pub(crate) textbook: bool,
    /// The Petri net the model stands for: references fused into their places, no objects.
    pub(crate) net: bool,
    /// The Petri-object model: objects in frames, links between them (its view of the objects).
    pub(crate) model: bool,
    /// The Petri-object model folded: objects as boxes (its folded view).
    pub(crate) folded: bool,
    pub(crate) objects: bool,
    pub(crate) templates: bool,
    pub(crate) scheme: bool,
    pub(crate) png: bool,
    pub(crate) scale: f32,
    pub(crate) transparent: bool,
    /// The language of the words added to the pictures ("an instance of"); `None`: the
    /// interface's.
    pub(crate) language: Option<Language>,
    /// How crossing lines are drawn; `None`: as in the window.
    pub(crate) crossings: Option<CrossingStyle>,
    /// The same where a link between objects is one of the lines.
    pub(crate) link_crossings: Option<CrossingStyle>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            open: false,
            textbook: true,
            net: true,
            model: true,
            folded: false,
            objects: false,
            templates: true,
            scheme: false,
            png: false,
            scale: 2.0,
            transparent: false,
            language: None,
            crossings: None,
            link_crossings: None,
        }
    }
}

impl Settings {
    pub(crate) fn extension(&self) -> &'static str {
        if self.png { "png" } else { "svg" }
    }

    pub(crate) fn background(&self) -> Option<Color32> {
        (!self.transparent).then_some(Color32::WHITE)
    }
}

/// A file name made of `parts`, without characters Windows refuses.
pub(crate) fn file_name(parts: &[&str], extension: &str) -> String {
    let name: String = parts
        .iter()
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.trim())
        .collect::<Vec<_>>()
        .join(" - ")
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = if name.is_empty() {
        "net".to_owned()
    } else {
        name
    };
    format!("{name}.{extension}")
}

/// The Petri net a Petri-object model stands for: every reference place fused into the place it
/// stands for (its arcs moved there), and no objects or templates.
pub(crate) fn fused(model: &petri_core::Net) -> petri_core::Net {
    let mut net = model.clone();
    // Where the copies of an object lead to places of their own, an arc to each.
    let more = crate::diagram::arcs_of_copies(model);
    net.arcs.extend(more.into_iter().map(|(_, arc)| arc));
    let targets: Vec<petri_core::PlaceId> = net.arcs.iter().map(|a| net.resolve(a.place)).collect();
    for (arc, place) in net.arcs.iter_mut().zip(targets) {
        arc.place = place;
        // Drawn as a plain net: with the bends of the view it was in, whatever it shows then.
        arc.bends = petri_core::ArcBends {
            objects: arc.bends.get(model.view).to_vec(),
            net: None,
        };
    }
    net.move_crossings(&|p| Some(model.resolve(p)), &Some);
    let references: Vec<petri_core::PlaceId> = net
        .places
        .iter()
        .enumerate()
        .filter(|(_, p)| p.reference.is_some())
        .map(|(i, _)| crate::diagram::place_id(i))
        .collect();
    // Names stay where the view it was in draws them.
    for n in crate::diagram::nodes(model) {
        let label = n.label(model);
        match n {
            crate::diagram::Node::Place(p) => net.places[p.0 as usize].label = label,
            crate::diagram::Node::Transition(t) => {
                let t = &mut net.transitions[t.0 as usize];
                t.label = label;
                t.orientation = t.turn(model.view);
                t.layouts.net_turn = None;
                t.layouts.folded_turn = None;
            }
        }
    }
    net.remove_places(&references);
    for place in &mut net.places {
        place.object = None;
        place.shared = false;
    }
    for transition in &mut net.transitions {
        transition.object = None;
    }
    net.objects.clear();
    net.templates.clear();
    net
}

/// Where each of several pictures goes in `root`: the net and the scheme in it, objects and
/// templates in folders of their own.
pub(crate) fn layout(
    root: &Path,
    pictures: Vec<Picture>,
    extension: &str,
) -> Vec<(PathBuf, Picture)> {
    pictures
        .into_iter()
        .map(|picture| {
            let name = match picture.group {
                Group::Net => "petri-net",
                Group::Model => "petri-object-model",
                Group::Folded => "petri-object-model-folded",
                Group::Scheme => "object-links",
                Group::Object | Group::Template => picture.name.as_str(),
            };
            let file = file_name(&[name], extension);
            let path = match picture.group.folder() {
                Some(folder) => root.join(folder).join(file),
                None => root.join(file),
            };
            (path, picture)
        })
        .collect()
}

/// Writes `pictures` as files at their paths, making folders as needed; `step` is told of each
/// before it is written. Returns the first error.
pub(crate) fn write(
    pictures: &[(PathBuf, Picture)],
    settings: &Settings,
    mut step: impl FnMut(usize, &Path),
) -> Result<(), String> {
    for (k, (path, picture)) in pictures.iter().enumerate() {
        step(k, path);
        let bytes = if settings.png {
            picture.png(settings.background(), settings.scale)?
        } else {
            picture.svg(settings.background()).into_bytes()
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", display(parent)))?;
        }
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", display(path)))?;
    }
    Ok(())
}

/// How an export that runs apart from the window is going.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub(crate) total: usize,
    pub(crate) done: usize,
    /// The file being written.
    pub(crate) current: String,
    /// When it is over: what to tell the user, or the error.
    pub(crate) outcome: Option<Result<String, String>>,
}

/// An export writing its files on a thread of its own: rasterizing at 4× takes a while.
#[derive(Debug)]
pub(crate) struct Job {
    pub(crate) progress: std::sync::Arc<std::sync::Mutex<Progress>>,
}

impl Job {
    pub(crate) fn start(
        ctx: &egui::Context,
        targets: Vec<(PathBuf, Picture)>,
        settings: Settings,
        done: String,
    ) -> Self {
        let progress = std::sync::Arc::new(std::sync::Mutex::new(Progress {
            total: targets.len(),
            ..Progress::default()
        }));
        let (shared, ctx) = (progress.clone(), ctx.clone());
        let set = move |f: &dyn Fn(&mut Progress)| {
            if let Ok(mut p) = shared.lock() {
                f(&mut p);
            }
            ctx.request_repaint();
        };
        std::thread::spawn(move || {
            let result = write(&targets, &settings, |k, path| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                set(&|p| {
                    p.done = k;
                    p.current.clone_from(&name);
                });
            });
            set(&|p| {
                p.done = p.total;
                p.outcome = Some(result.clone().map(|()| done.clone()));
            });
        });
        Self { progress }
    }
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

/// The scheme of the objects, as in the coursework: a card per object (a small picture of its
/// net, its name, its template, and its ports: the places it shares), in columns as the objects
/// stand on the net, and right-angled lines between the ports of a shared place. Returns the
/// texts, which the painter does not hold.
pub(crate) fn draw_cards(painter: &egui::Painter, net: &petri_core::Net) -> Vec<Text> {
    use std::collections::BTreeMap;

    use petri_core::PlaceId;

    use crate::diagram::{self, Node};

    const HEAD: f32 = 58.0;
    const ROW: f32 = 17.0;
    const PAD: f32 = 10.0;
    const GAP_X: f32 = 190.0;
    const GAP_Y: f32 = 40.0;
    const SOCKET: f32 = 4.5;
    let ink = Color32::BLACK;
    let mut texts = Vec::new();

    let frames = diagram::frames(net);
    let objects: Vec<u32> = frames.iter().map(|f| f.object.0).collect();
    if objects.is_empty() {
        return texts;
    }
    let frame = |o: u32| frames.iter().find(|f| f.object.0 == o).map(|f| f.rect);
    let name = |p: PlaceId| net.place_name(p).to_owned();

    // Links: (object, port name) – (object, port name), one per reference place.
    let mut pairs: Vec<((u32, String), (u32, String))> = Vec::new();
    let mut ports: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for (i, place) in net.places.iter().enumerate() {
        let (Some(target), Some(owner)) = (place.reference, place.object) else {
            continue;
        };
        let Some(other) = Node::Place(target).object(net) else {
            continue;
        };
        if other == owner {
            continue;
        }
        let reference = diagram::place_id(i);
        // References of one object to places of the same name: by the place's object.
        let clash = net.places.iter().enumerate().any(|(j, q)| {
            j != i
                && q.object == Some(owner)
                && q.reference
                    .is_some_and(|t| t != target && name(t) == name(target))
        });
        let mine = (
            owner.0,
            if clash {
                net.qualified_place_name(target)
            } else {
                name(reference)
            },
        );
        let theirs = (other.0, name(target));
        for (o, n) in [&mine, &theirs] {
            let list = ports.entry(*o).or_default();
            if !list.contains(n) {
                list.push(n.clone());
            }
        }
        pairs.push((mine, theirs));
    }
    for list in ports.values_mut() {
        list.sort();
    }

    // Columns by the centres of the frames, top to bottom.
    let mut order = objects.clone();
    order.sort_by(|a, b| {
        let x = |o: u32| frame(o).map_or(0.0, |r| r.center().x);
        x(*a).total_cmp(&x(*b))
    });
    let mut columns: Vec<(f32, Vec<u32>)> = Vec::new();
    for o in order {
        let cx = frame(o).map_or(0.0, |r| r.center().x);
        match columns.last_mut() {
            Some((x, items)) if (cx - *x).abs() < 120.0 => items.push(o),
            _ => columns.push((cx, vec![o])),
        }
    }
    for (_, items) in &mut columns {
        items.sort_by(|a, b| {
            let y = |o: u32| frame(o).map_or(0.0, |r| r.center().y);
            y(*a).total_cmp(&y(*b))
        });
    }
    let width_of = |o: u32| {
        let object = &net.objects[o as usize];
        let mut w = Text::new(Pos2::ZERO, object.label(), 11.0, Anchor::Middle).width() + 40.0;
        for p in ports.get(&o).into_iter().flatten() {
            w = w.max(Text::new(Pos2::ZERO, p, 10.0, Anchor::Start).width() + 30.0);
        }
        w.max(150.0)
    };
    let mut cards: BTreeMap<u32, Rect> = BTreeMap::new();
    let mut column_of: BTreeMap<u32, usize> = BTreeMap::new();
    let mut x = 0.0;
    for (c, (_, items)) in columns.iter().enumerate() {
        let w = items.iter().map(|&o| width_of(o)).fold(0.0, f32::max);
        let heights: Vec<f32> = items
            .iter()
            .map(|o| HEAD + ROW * ports.get(o).map_or(0, Vec::len) as f32 + PAD)
            .collect();
        let total = heights.iter().sum::<f32>() + GAP_Y * (items.len() as f32 - 1.0);
        let mut y = -total / 2.0;
        for (&o, h) in items.iter().zip(heights) {
            cards.insert(o, Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)));
            column_of.insert(o, c);
            y += h + GAP_Y;
        }
        x += w + GAP_X;
    }
    let last_x = cards.values().map(|r| r.min.x).fold(f32::MIN, f32::max);

    // Which side of its card each linked port is on.
    let mut side: BTreeMap<(u32, String), bool> = BTreeMap::new(); // true: right
    for ((a, na), (b, nb)) in &pairs {
        let (ra, rb) = (cards[a], cards[b]);
        if ra.min.x == rb.min.x {
            let right = ra.min.x != last_x;
            side.insert((*a, na.clone()), right);
            side.insert((*b, nb.clone()), right);
        } else {
            let left_to_right = ra.min.x < rb.min.x;
            side.insert((*a, na.clone()), left_to_right);
            side.insert((*b, nb.clone()), !left_to_right);
        }
    }
    let port_y = |ports: &BTreeMap<u32, Vec<String>>, o: u32, p: &str| {
        let k = ports[&o].iter().position(|n| n == p).unwrap_or(0);
        cards[&o].min.y + HEAD + ROW * k as f32 + ROW / 2.0
    };
    // Ports in order: left side, right side, unlinked; on a side by the height of the partner.
    let mut partners: BTreeMap<(u32, String), Vec<(u32, String)>> = BTreeMap::new();
    for (a, b) in &pairs {
        partners.entry(a.clone()).or_default().push(b.clone());
        partners.entry(b.clone()).or_default().push(a.clone());
    }
    for _ in 0..3 {
        let snapshot = ports.clone();
        for (&o, list) in &mut ports {
            list.sort_by(|p, q| {
                let key = |n: &String| {
                    let s = match side.get(&(o, n.clone())) {
                        Some(false) => 0,
                        Some(true) => 1,
                        None => 2,
                    };
                    let ys: Vec<f32> = partners
                        .get(&(o, n.clone()))
                        .into_iter()
                        .flatten()
                        .map(|(j, m)| port_y(&snapshot, *j, m))
                        .collect();
                    let y = if ys.is_empty() {
                        0.0
                    } else {
                        ys.iter().sum::<f32>() / ys.len() as f32
                    };
                    (s, y)
                };
                let (a, b) = (key(p), key(q));
                a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(p.cmp(q))
            });
        }
    }

    // The cards.
    for (&o, &rect) in &cards {
        let object = &net.objects[o as usize];
        painter.rect(
            rect,
            9.0,
            Color32::WHITE,
            Stroke::new(1.5, ink),
            StrokeKind::Inside,
        );
        mini_net(
            painter,
            net,
            o,
            &ports,
            Rect::from_min_max(
                rect.min + Vec2::new(30.0, 6.0),
                Pos2::new(rect.max.x - 30.0, rect.min.y + 25.0),
            ),
        );
        let mut title = Text::new(
            Pos2::new(rect.center().x, rect.min.y + 41.0),
            object.label(),
            11.0,
            Anchor::Middle,
        );
        title.bold = true;
        texts.push(title);
        if let Some(t) = &object.template
            && *t != object.name
        {
            let mut kind = Text::new(
                Pos2::new(rect.center().x, rect.min.y + 53.0),
                format!(": {t}"),
                9.5,
                Anchor::Middle,
            );
            kind.italic = true;
            kind.color = Color32::from_gray(0x44);
            texts.push(kind);
        }
        for p in ports.get(&o).into_iter().flatten() {
            let y = port_y(&ports, o, p);
            let s = side.get(&(o, p.clone())).copied();
            let (anchor, x) = match s {
                Some(true) => (Anchor::End, rect.max.x - 12.0),
                Some(false) => (Anchor::Start, rect.min.x + 12.0),
                None => (Anchor::Middle, rect.center().x),
            };
            let mut text = Text::new(Pos2::new(x, y + 3.6), p, 10.0, anchor);
            if s.is_none() {
                text.color = Color32::from_gray(0x88);
            }
            texts.push(text);
            if let Some(right) = s {
                // A half disc on the edge of the card.
                let (edge, from) = if right {
                    (rect.max.x, -90.0_f32)
                } else {
                    (rect.min.x, 90.0)
                };
                let points: Vec<Pos2> = (0..=12)
                    .map(|k| {
                        let a = (from + 15.0 * k as f32).to_radians();
                        Pos2::new(edge + SOCKET * a.cos(), y - SOCKET * a.sin())
                    })
                    .collect();
                painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
            }
        }
    }

    // Right-angled lines. Every source port has a lane of its own in the gap after its column;
    // a line that skips columns runs past them at a height free of cards.
    struct Line {
        xa: f32,
        xb: f32,
        ya: f32,
        yb: f32,
        /// (gap, trunk, from y, to y)
        segments: Vec<(usize, String, f32, f32)>,
    }
    let mut lines = Vec::new();
    let mut loops: BTreeMap<(usize, String), bool> = BTreeMap::new();
    let mut used = Vec::new();
    for ((a, na), (b, nb)) in &pairs {
        let ((a, na), (b, nb)) = if cards[a].min.x > cards[b].min.x {
            ((*b, nb.clone()), (*a, na.clone()))
        } else {
            ((*a, na.clone()), (*b, nb.clone()))
        };
        let (ya, yb) = (port_y(&ports, a, &na), port_y(&ports, b, &nb));
        let trunk = format!("{a}:{na}");
        let (ca, cb) = (column_of[&a], column_of[&b]);
        if ca == cb {
            let right = ca + 1 < columns.len();
            let edge = if right {
                cards[&a].max.x
            } else {
                cards[&a].min.x
            };
            let gap = if right { ca } else { ca.saturating_sub(1) };
            loops.insert((gap, trunk.clone()), right);
            lines.push(Line {
                xa: edge,
                xb: edge,
                ya,
                yb,
                segments: vec![(gap, trunk, ya, yb)],
            });
            continue;
        }
        let mut segments = Vec::new();
        if cb == ca + 1 {
            segments.push((ca, trunk, ya, yb));
        } else {
            // A height clear of the cards in the columns between.
            let blocks: Vec<(f32, f32)> = (ca + 1..cb)
                .flat_map(|c| {
                    columns[c]
                        .1
                        .iter()
                        .map(|o| (cards[o].min.y - 10.0, cards[o].max.y + 10.0))
                })
                .collect();
            let top = blocks.iter().map(|b| b.0).fold(f32::MAX, f32::min) - 8.0;
            let bottom = blocks.iter().map(|b| b.1).fold(f32::MIN, f32::max) + 8.0;
            let mut candidates = vec![ya, yb, top, bottom];
            for (_, items) in &columns[ca + 1..cb] {
                let mut ys: Vec<(f32, f32)> = items
                    .iter()
                    .map(|o| (cards[o].min.y, cards[o].max.y))
                    .collect();
                ys.sort_by(|p, q| p.0.total_cmp(&q.0));
                candidates.extend(ys.windows(2).map(|w| (w[0].1 + w[1].0) / 2.0));
            }
            let clear = |y: f32| blocks.iter().all(|&(lo, hi)| !(lo < y && y < hi));
            let cost = |y: f32| {
                let moves = u8::from(y != ya) + u8::from(y != yb);
                (moves, (y - ya).abs() + (y - yb).abs())
            };
            let mut best = candidates
                .into_iter()
                .filter(|&y| clear(y))
                .min_by(|p, q| {
                    let (a, b) = (cost(*p), cost(*q));
                    a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
                })
                .unwrap_or(top);
            let step = if best <= top { -8.0 } else { 8.0 };
            while used.iter().any(|u: &f32| (best - u).abs() < 6.0) && best != ya && best != yb {
                best += step;
            }
            used.push(best);
            if best != ya {
                segments.push((ca, trunk, ya, best));
            }
            if best != yb {
                segments.push((cb - 1, format!("in:{b}:{nb}:{a}"), best, yb));
            }
        }
        lines.push(Line {
            xa: cards[&a].max.x,
            xb: cards[&b].min.x,
            ya,
            yb,
            segments,
        });
    }
    // Lanes in each gap: lines going down take the left lanes, the lower the start the further
    // left; lines going up the reverse; loops of a column the lane nearest to it.
    let mut lanes: BTreeMap<(usize, String), f32> = BTreeMap::new();
    let gaps: std::collections::BTreeSet<usize> = lines
        .iter()
        .flat_map(|l| l.segments.iter().map(|s| s.0))
        .collect();
    let column_x: Vec<(f32, f32)> = columns
        .iter()
        .map(|(_, items)| (cards[&items[0]].min.x, cards[&items[0]].max.x))
        .collect();
    for gap in gaps {
        let mut trunks: BTreeMap<String, (f32, Vec<f32>)> = BTreeMap::new();
        for line in &lines {
            for (g, trunk, y0, y1) in &line.segments {
                if *g == gap {
                    trunks
                        .entry(trunk.clone())
                        .or_insert((*y0, Vec::new()))
                        .1
                        .push(*y1);
                }
            }
        }
        let key = |trunk: &String, (ya, ybs): &(f32, Vec<f32>)| -> (i32, f32) {
            if let Some(&right) = loops.get(&(gap, trunk.clone())) {
                return (if right { -1 } else { 2 }, *ya);
            }
            let down = ybs.iter().sum::<f32>() / ybs.len() as f32 >= *ya;
            if down { (0, -ya) } else { (1, *ya) }
        };
        let mut order: Vec<(&String, (i32, f32))> =
            trunks.iter().map(|(t, v)| (t, key(t, v))).collect();
        order.sort_by(|a, b| a.1.0.cmp(&b.1.0).then(a.1.1.total_cmp(&b.1.1)));
        let (from, to) = (
            column_x[gap].1,
            column_x
                .get(gap + 1)
                .map_or(column_x[gap].1 + GAP_X, |c| c.0),
        );
        let n = order.len() as f32;
        for (k, (trunk, _)) in order.into_iter().enumerate() {
            lanes.insert(
                (gap, trunk.clone()),
                from + (to - from) * (k as f32 + 1.0) / (n + 1.0),
            );
        }
    }
    for line in &lines {
        let mut points = vec![Pos2::new(line.xa, line.ya)];
        for (g, trunk, y0, y1) in &line.segments {
            let x = lanes[&(*g, trunk.clone())];
            points.push(Pos2::new(x, *y0));
            points.push(Pos2::new(x, *y1));
        }
        points.push(Pos2::new(line.xb, line.yb));
        painter.add(Shape::line(points, Stroke::new(1.4, ink)));
    }
    texts
}

/// A small grey picture of object `o`'s net inside `area`; its ports shaded.
fn mini_net(
    painter: &egui::Painter,
    net: &petri_core::Net,
    o: u32,
    ports: &std::collections::BTreeMap<u32, Vec<String>>,
    area: Rect,
) {
    use crate::diagram::{self, Node};

    let members = diagram::members(net, petri_core::ObjectId(o));
    let mut bounds = Rect::NOTHING;
    for n in &members {
        bounds.extend_with(n.position(net));
    }
    if !bounds.is_finite() {
        return;
    }
    let k = (area.width() / bounds.width().max(1.0)).min(area.height() / bounds.height().max(1.0));
    let origin = area.center() - bounds.size() * k / 2.0;
    let at = |n: Node| origin + (n.position(net) - bounds.min) * k;
    let grey = Color32::from_gray(0x8a);
    for arc in &net.arcs {
        let (p, t) = (Node::Place(arc.place), Node::Transition(arc.transition));
        if members.contains(&p) && members.contains(&t) {
            painter.line_segment([at(p), at(t)], Stroke::new(0.6, Color32::from_gray(0x9a)));
        }
    }
    let names = ports.get(&o);
    for &n in &members {
        match n {
            Node::Place(p) => {
                let port = names.is_some_and(|list| list.iter().any(|m| m == net.place_name(p)));
                let fill = if port {
                    Color32::from_gray(0xc8)
                } else {
                    Color32::WHITE
                };
                painter.circle(at(n), 2.6, fill, Stroke::new(0.6, grey));
            }
            Node::Transition(_) => {
                painter.rect_filled(
                    Rect::from_center_size(at(n), Vec2::new(2.0, 6.4)),
                    0.0,
                    grey,
                );
            }
        }
    }
}

/// The choice of one view of the net to export; not to be ticked while the net has no such view.
fn view_choice(ui: &mut egui::Ui, made: bool, chosen: &mut bool, text: &str) -> egui::Response {
    if made {
        return ui.checkbox(chosen, text);
    }
    ui.add_enabled(false, egui::Checkbox::new(&mut false, text))
        .on_disabled_hover_text(tr(
            "The document has no such view: add it with ＋ at the top of the window",
        ))
}

impl crate::app::App {
    /// The export window: what to export, in what format.
    pub(crate) fn export_window(&mut self, ctx: &egui::Context) {
        if self.export_job.is_some() {
            self.export_progress(ctx);
            return;
        }
        if !self.export.open {
            return;
        }
        let document = self.document();
        let objects = document.objects.len();
        let templates = document.templates.len();
        // Only the views the user has made have a drawing to export.
        let has = |view| document.has_view(view);
        let net = has(petri_core::View::Net);
        let model = has(petri_core::View::Objects);
        let folded = objects > 0 && has(petri_core::View::Folded);
        let mut open = true;
        let mut go = false;
        let in_window = [self.crossings, self.link_crossings];
        let settings = &mut self.export;
        egui::Window::new(tr("Export picture"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Style"));
                    ui.selectable_value(&mut settings.textbook, true, tr("Figure"))
                        .on_hover_text(tr(
                            "As figures in a report: black on white, places shared with other \
                             objects shaded, parameters in italics, DejaVu Sans",
                        ));
                    ui.selectable_value(&mut settings.textbook, false, tr("As on the canvas"))
                        .on_hover_text(tr("As the editor draws it, in the light theme"));
                });
                ui.separator();
                ui.label(egui::RichText::new(tr("What")).strong());
                view_choice(ui, net, &mut settings.net, tr("The Petri net")).on_hover_text(tr(
                    "The one net the model stands for: every reference place fused into its \
                     place, without objects",
                ));
                view_choice(ui, model, &mut settings.model, tr("The Petri-object model"))
                    .on_hover_text(tr(
                        "The objects in their frames, with dashed lines from each reference place \
                     to its place",
                    ));
                view_choice(
                    ui,
                    folded,
                    &mut settings.folded,
                    tr("The Petri-object model, folded"),
                )
                .on_hover_text(tr("The objects as boxes, laid out as in the Folded view"));
                ui.add_enabled(
                    objects > 0,
                    egui::Checkbox::new(
                        &mut settings.objects,
                        trf!("Each Petri object, a picture each ({objects})", objects),
                    ),
                );
                ui.add_enabled(
                    templates > 0,
                    egui::Checkbox::new(
                        &mut settings.templates,
                        trf!("Each template ({templates})", templates),
                    ),
                );
                ui.add_enabled(
                    objects > 0,
                    egui::Checkbox::new(&mut settings.scheme, tr("Scheme of the objects")),
                )
                .on_hover_text(tr(
                    "A card per object with the places it shares (its ports), and lines \
                     between the ports of one place",
                ));
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Format"));
                    ui.selectable_value(&mut settings.png, false, "SVG")
                        .on_hover_text(tr(
                            "Vector: sharp at any size, editable in Inkscape and others",
                        ));
                    ui.selectable_value(&mut settings.png, true, "PNG");
                });
                if settings.png {
                    ui.horizontal(|ui| {
                        ui.label(tr("Scale"));
                        for scale in [1.0, 2.0, 3.0, 4.0] {
                            ui.selectable_value(&mut settings.scale, scale, format!("{scale}×"));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Background"));
                    ui.selectable_value(&mut settings.transparent, false, tr("White"));
                    ui.selectable_value(&mut settings.transparent, true, tr("Transparent"));
                });
                egui::Grid::new("export-crossings").show(ui, |ui| {
                    let chosen = [&mut settings.crossings, &mut settings.link_crossings];
                    let names = [tr("Crossings of arcs"), tr("Crossings of links")];
                    for ((chosen, name), in_window) in chosen.into_iter().zip(names).zip(in_window)
                    {
                        ui.label(name);
                        let shown = chosen.unwrap_or(in_window);
                        for style in CrossingStyle::ALL {
                            let name = crate::links::crossing_name(style);
                            if (ui.selectable_label(shown == style, name))
                                .on_hover_text(crate::links::crossing_hint(style))
                                .clicked()
                            {
                                *chosen = Some(style);
                            }
                        }
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Language of captions")).on_hover_text(tr(
                        "Of the words added to the pictures, such as “an instance of”; the names \
                         in the net stay as they are",
                    ));
                    let shown = settings.language.unwrap_or_else(language);
                    for language in Language::ALL {
                        if ui
                            .selectable_label(shown == language, language.name())
                            .clicked()
                        {
                            settings.language = Some(language);
                        }
                    }
                });
                ui.separator();
                let count = usize::from(settings.net && net)
                    + usize::from(settings.model && model)
                    + usize::from(settings.folded && folded)
                    + if settings.objects && objects > 0 {
                        objects
                    } else {
                        0
                    }
                    + if settings.templates && templates > 0 {
                        templates
                    } else {
                        0
                    }
                    + usize::from(settings.scheme && objects > 0);
                ui.label(
                    egui::RichText::new(match count {
                        0 => tr("Choose what to export.").to_owned(),
                        1 => tr("One file: you choose its name.").to_owned(),
                        n => trf!("{n} files: you choose the folder.", n),
                    })
                    .weak(),
                );
                if ui
                    .add_enabled(count > 0, egui::Button::new(tr("Export…")))
                    .clicked()
                {
                    go = true;
                }
            });
        if !open {
            self.export.open = false;
        }
        if go {
            self.run_export(ctx, &document);
        }
    }

    /// The window of an export that is writing its files, and its outcome when it is over.
    fn export_progress(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.export_job else {
            return;
        };
        let (total, done, current, outcome) = match job.progress.lock() {
            Ok(mut p) => (p.total, p.done, p.current.clone(), p.outcome.take()),
            Err(_) => (
                1,
                1,
                String::new(),
                Some(Err(tr("the export stopped").to_owned())),
            ),
        };
        if let Some(outcome) = outcome {
            self.export_job = None;
            match outcome {
                Ok(done) => {
                    self.info(done);
                    self.export.open = false;
                }
                Err(e) => self.error(trf!("Could not export: {e}", e = crate::i18n::problem(&e))),
            }
            return;
        }
        egui::Window::new(tr("Exporting"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(320.0);
                #[allow(clippy::cast_precision_loss)]
                let share = done as f32 / total.max(1) as f32;
                ui.add(
                    egui::ProgressBar::new(share)
                        .text(trf!("{done} of {total}", done, total))
                        .animate(true),
                );
                ui.label(egui::RichText::new(trf!("Writing {current}", current)).weak());
            });
    }

    /// Draws the pictures `settings` asks for of `document` (of templates, only the one named
    /// `only_template` if given), whatever tab is shown.
    pub(crate) fn draw_pictures(
        &mut self,
        ctx: &egui::Context,
        document: &petri_core::Net,
        settings: &Settings,
        only_template: Option<&str>,
    ) -> Vec<Picture> {
        let in_window = (self.crossings, self.link_crossings);
        self.crossings = settings.crossings.unwrap_or(in_window.0);
        self.link_crossings = settings.link_crossings.unwrap_or(in_window.1);
        let pictures = in_language(settings.language.unwrap_or_else(language), || {
            self.draw_in_language(ctx, document, settings, only_template)
        });
        (self.crossings, self.link_crossings) = in_window;
        pictures
    }

    fn draw_in_language(
        &mut self,
        ctx: &egui::Context,
        document: &petri_core::Net,
        settings: &Settings,
        only_template: Option<&str>,
    ) -> Vec<Picture> {
        let has_objects = !document.objects.is_empty();
        // Draw from the whole net, whatever tab is shown; put back after.
        let saved = (
            std::mem::replace(&mut self.net, document.clone()),
            self.stash.take(),
            self.tab.take(),
        );
        // Each picture of the model is drawn in its own view, with its own layout.
        let unfolded = crate::views::in_view(document, petri_core::View::Objects);
        let mut pictures = Vec::new();
        if settings.net && document.has_view(petri_core::View::Net) {
            self.net = fused(&crate::views::in_view(document, petri_core::View::Net));
            // Fused, the net has no references to hide: draw it as a plain net.
            self.net.view = petri_core::View::Objects;
            let picture = self.picture(ctx, "", None, settings.textbook, false);
            pictures.extend(picture.map(|p| p.in_group(Group::Net)));
        }
        if settings.model && document.has_view(petri_core::View::Objects) {
            self.net = unfolded.clone();
            let picture = self.picture(ctx, "model", None, settings.textbook, true);
            pictures.extend(picture.map(|p| p.in_group(Group::Model)));
        }
        if settings.folded && has_objects && document.has_view(petri_core::View::Folded) {
            self.net = crate::views::in_view(document, petri_core::View::Folded);
            let picture = self.picture(ctx, "folded", None, settings.textbook, true);
            pictures.extend(picture.map(|p| p.in_group(Group::Folded)));
        }
        if settings.objects && has_objects {
            self.net = unfolded.clone();
            for frame in crate::diagram::frames(&unfolded) {
                let crop = Rect::from_min_max(
                    frame.rect.min - Vec2::new(0.0, crate::diagram::FRAME_TITLE),
                    frame.rect.max,
                )
                .expand(2.0);
                let object = &unfolded.objects[frame.object.0 as usize];
                let name = object.name.clone();
                // A figure has a title instead of the frame.
                let header = match &object.template {
                    Some(t) => vec![object.label(), trf!("an instance of {t}", t)],
                    None => vec![object.label()],
                };
                let picture =
                    self.picture(ctx, name, Some(crop), settings.textbook, !settings.textbook);
                pictures.extend(picture.map(|p| {
                    let p = p.in_group(Group::Object);
                    if settings.textbook {
                        p.with_header(&header)
                    } else {
                        p
                    }
                }));
            }
        }
        if settings.templates {
            for (i, template) in document.templates.iter().enumerate() {
                if only_template.is_some_and(|name| name != template.name) {
                    continue;
                }
                self.net = template.net.clone();
                self.stash = Some(document.clone());
                self.tab = Some(i);
                let instances: Vec<&str> = crate::templates::instances(document, &template.name)
                    .into_iter()
                    .map(|o| document.objects[o.0 as usize].name.as_str())
                    .collect();
                let mut header = vec![template.name.clone()];
                match instances.len() {
                    0 => {}
                    1 => header.push(trf!("1 instance: {a}", a = instances[0])),
                    n => header.push(trf!("{n} instances: {a}", n, a = instances.join(", "))),
                }
                let picture =
                    self.picture(ctx, template.name.clone(), None, settings.textbook, false);
                pictures.extend(picture.map(|p| p.in_group(Group::Template).with_header(&header)));
            }
            self.stash = None;
            self.tab = None;
        }
        if settings.scheme && has_objects {
            let mut texts = Vec::new();
            // The view of the net has no frames to place the cards by.
            let placed = match document.view {
                petri_core::View::Net => &unfolded,
                _ => document,
            };
            let picture = Picture::capture(ctx, "objects", None, |painter| {
                texts = draw_cards(painter, placed);
            });
            pictures.extend(picture.map(|p| {
                p.with_texts(texts, settings.textbook)
                    .in_group(Group::Scheme)
            }));
        }
        (self.net, self.stash, self.tab) = saved;
        pictures
    }

    /// Draws the chosen pictures of `document` and writes them where the user says.
    fn run_export(&mut self, ctx: &egui::Context, document: &petri_core::Net) {
        let settings = self.export.clone();
        let mut pictures = self.draw_pictures(ctx, document, &settings, None);

        if pictures.is_empty() {
            self.info(tr("Nothing to export: the net is empty."));
            return;
        }
        let extension = settings.extension();
        let filter = if settings.png { "PNG" } else { "SVG" };
        let base = document.name.trim().to_owned();
        let (targets, done) = if pictures.len() == 1 {
            let only = pictures.remove(0);
            let name = match only.group {
                Group::Net => file_name(&[&base], extension),
                Group::Model => file_name(&[&base, "model"], extension),
                Group::Folded => file_name(&[&base, "model", "folded"], extension),
                Group::Scheme => file_name(&[&base, "links"], extension),
                Group::Object => file_name(&[&base, &only.name], extension),
                Group::Template => file_name(&[&base, "template", &only.name], extension),
            };
            let Some(path) = rfd::FileDialog::new()
                .add_filter(filter, &[extension])
                .set_file_name(name)
                .save_file()
            else {
                return;
            };
            let done = trf!("Exported {a}.", a = display(&path));
            (vec![(path, only)], done)
        } else {
            let Some(folder) = rfd::FileDialog::new()
                .set_title(tr("Folder for the pictures"))
                .pick_folder()
            else {
                return;
            };
            // A folder named after the net, with the net and the scheme, objects/ and templates/.
            let root = folder.join(file_name(&[&base], "").trim_end_matches('.'));
            let n = pictures.len();
            let done = trf!("Exported {n} pictures to {a}.", n, a = display(&root));
            (layout(&root, pictures, extension), done)
        };
        self.export_job = Some(Job::start(ctx, targets, settings, done));
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Pos2;
    use petri_core::Net;

    use super::*;
    use crate::app::App;
    use crate::diagram::{self, add_place, add_reference, add_transition, connect, make_object};

    /// Two objects sharing a place: a producer and a consumer.
    fn net() -> Net {
        let mut net = Net::new("export");
        let t = add_transition(&mut net, Pos2::new(0.0, 0.0));
        let p = add_place(&mut net, Pos2::new(80.0, 0.0));
        connect(&mut net, t, p, "standard");
        make_object(&mut net, &[t, p]);
        let u = add_transition(&mut net, Pos2::new(300.0, 0.0));
        let consumer = make_object(&mut net, &[u]);
        let diagram::Node::Place(p) = p else {
            unreachable!()
        };
        let r = add_reference(&mut net, p, Some(consumer));
        connect(&mut net, diagram::Node::Place(r), u, "standard");
        net
    }

    /// Runs `f` inside a frame of a headless egui context, where text can be laid out.
    fn in_frame<R>(f: impl FnOnce(&egui::Context) -> R) -> R {
        let ctx = egui::Context::default();
        let mut result = None;
        let mut f = Some(f);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(f) = f.take() {
                result = Some(f(ui.ctx()));
            }
        });
        // No renderer takes the font texture here.
        output.textures_delta.clear();
        result.unwrap()
    }

    #[test]
    fn the_net_becomes_svg_and_png() {
        let picture = in_frame(|ctx| {
            let mut app = App::default();
            app.net = net();
            app.picture(ctx, "", None, false, true).unwrap()
        });
        let svg = picture.svg(Some(Color32::WHITE));
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("<circle"));
        assert!(svg.contains("<rect"));
        assert!(svg.contains(">P1</text>"));
        // The reference place is dashed: no shaded ports in the canvas's style.
        assert!(!svg.contains("#c8c8c8"));
        // Two objects: their frames' titles.
        assert!(svg.contains(">Object1</text>") && svg.contains(">Object2</text>"));
        let png = picture.png(None, 2.0).unwrap();
        assert_eq!(&png[1..4], b"PNG");
    }

    /// Two arcs that cross, one of them red, in each style of crossings.
    #[test]
    fn crossings_and_colours_are_drawn_as_chosen() {
        let mut document = Net::new("N");
        document.views = vec![petri_core::View::Objects];
        for (y, z) in [(0.0, 100.0), (100.0, 0.0)] {
            let p = add_place(&mut document, Pos2::new(0.0, y));
            let t = add_transition(&mut document, Pos2::new(200.0, z));
            connect(&mut document, p, t, "standard");
        }
        document.arcs[0].color = Some(petri_core::Rgb([200, 16, 32]));
        let svg = |window, chosen| {
            in_frame(|ctx| {
                let mut app = App::default();
                app.crossings = window;
                app.crossing_size = 10.0;
                let settings = Settings {
                    crossings: chosen,
                    ..Settings::default()
                };
                let pictures = app.draw_pictures(ctx, &document, &settings, None);
                assert_eq!(app.crossings, window);
                pictures[0].svg(None)
            })
        };
        let circles = |svg: &str| svg.matches("<circle").count();
        let hops = svg(CrossingStyle::Hops, None);
        assert!(hops.contains("#c81020"));
        assert_eq!(circles(&hops), 2);
        let dots = svg(CrossingStyle::Hops, Some(CrossingStyle::Dots));
        assert_eq!(circles(&dots), 3);
        assert_eq!(svg(CrossingStyle::Dots, None), dots);
        let hollow = svg(CrossingStyle::Circles, None);
        assert_eq!(circles(&hollow), 3);
        assert_ne!(hollow, dots);
        // As large as chosen in the window: 10 across.
        assert!(dots.contains(r#"r="5.00""#), "{dots}");
        let crosses = svg(CrossingStyle::Crosses, None);
        assert_eq!(circles(&crosses), 2);
        let plain = svg(CrossingStyle::Dots, Some(CrossingStyle::Plain));
        assert_eq!(circles(&plain), 2);
        assert!(plain.len() < hops.len());
        assert!(plain.len() < crosses.len());
    }

    #[test]
    fn a_figure_shades_shared_places_and_has_no_frames() {
        let picture = in_frame(|ctx| {
            let mut app = App::default();
            app.net = net();
            app.picture(ctx, "", None, true, false).unwrap()
        });
        let svg = picture.svg(Some(Color32::WHITE));
        assert!(svg.contains("DejaVu Sans"));
        // The place and its reference: shaded ports.
        assert_eq!(svg.matches("fill=\"#c8c8c8\"").count(), 2);
        assert!(!svg.contains(">Object1</text>"));
    }

    /// The words added to the pictures are in the language chosen for them, whatever the
    /// interface's; the names of SVG's own values are never translated.
    #[test]
    fn captions_are_in_the_language_of_the_export() {
        let mut document = Net::new("N");
        let t = diagram::add_transition(&mut document, Pos2::ZERO);
        let object = diagram::make_object(&mut document, &[t]);
        crate::templates::from_object(&mut document, object).unwrap();
        let svg = |interface, captions| {
            let ctx = egui::Context::default();
            let settings = Settings {
                net: false,
                model: false,
                objects: true,
                templates: false,
                language: captions,
                ..Settings::default()
            };
            let mut pictures = Vec::new();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                pictures = in_language(interface, || {
                    let mut app = App::default();
                    let pictures = app.draw_pictures(ui.ctx(), &document, &settings, None);
                    assert_eq!(language(), interface);
                    pictures.iter().map(|p| p.svg(None)).collect()
                });
            });
            output.textures_delta.clear();
            pictures.remove(0)
        };
        let (en, uk) = (Language::English, Language::Ukrainian);
        for (interface, captions, words) in [
            (en, None, "an instance of"),
            (en, Some(uk), "екземпляр шаблону"),
            (uk, None, "екземпляр шаблону"),
            (uk, Some(en), "an instance of"),
        ] {
            let svg: String = svg(interface, captions);
            assert!(svg.contains(words), "{interface:?} {captions:?}: {svg}");
            assert!(!svg.contains("нормальний"), "{svg}");
        }
    }

    #[test]
    fn the_scheme_has_a_card_per_object_and_a_line_between_ports() {
        let net = net();
        let picture = in_frame(|ctx| {
            let mut texts = Vec::new();
            let picture = Picture::capture(ctx, "objects", None, |p| texts = draw_cards(p, &net));
            picture.unwrap().with_texts(texts, true)
        });
        let svg = picture.svg(None);
        assert_eq!(svg.matches("font-weight=\"bold\"").count(), 2);
        assert!(svg.contains(">Object1</text>") && svg.contains(">Object2</text>"));
        // The shared place is a port of both cards, linked by one line.
        assert_eq!(svg.matches(">P1</text>").count(), 2);
        assert_eq!(svg.matches("<polyline").count(), 1);
    }

    #[test]
    fn labels_above_the_nodes_and_titles_stay_inside_the_picture() {
        let picture = in_frame(|ctx| {
            let mut app = App::default();
            app.net = net();
            app.picture(ctx, "", None, true, true)
                .unwrap()
                .with_header(&["Title".into(), "a line".into()])
        });
        for text in &picture.texts {
            let b = text.bounds();
            assert!(b.min.x >= 0.0 && b.min.y >= 0.0, "{} at {:?}", text.text, b);
            assert!(b.max.x <= picture.size.x && b.max.y <= picture.size.y);
        }
        // The header is above every other text.
        let header = picture
            .texts
            .iter()
            .find(|t| t.text == "a line")
            .unwrap()
            .at
            .y;
        assert!(
            picture
                .texts
                .iter()
                .filter(|t| t.text != "Title" && t.text != "a line")
                .all(|t| t.bounds().min.y > header)
        );
        // An object's template follows its name in one line.
        assert!(
            picture.svg(None).contains("<tspan")
                || picture.texts.iter().all(|t| t.suffix.is_none())
        );
    }

    #[test]
    fn several_pictures_go_into_folders_by_kind() {
        let picture = |name: &str, group| Picture {
            name: name.into(),
            size: Vec2::splat(10.0),
            shapes: Vec::new(),
            texts: Vec::new(),
            textbook: true,
            offset: Vec2::ZERO,
            group,
        };
        let root = Path::new("out");
        let paths: Vec<PathBuf> = layout(
            root,
            vec![
                picture("", Group::Net),
                picture("model", Group::Model),
                picture("objects", Group::Scheme),
                picture("Queue 1", Group::Object),
                picture("Queue", Group::Template),
            ],
            "png",
        )
        .into_iter()
        .map(|(p, _)| p)
        .collect();
        assert_eq!(
            paths,
            [
                root.join("petri-net.png"),
                root.join("petri-object-model.png"),
                root.join("object-links.png"),
                root.join("objects").join("Queue 1.png"),
                root.join("templates").join("Queue.png"),
            ]
        );
    }

    #[test]
    fn the_petri_net_fuses_references_and_has_no_objects() {
        let model = net();
        let net = fused(&model);
        assert!(net.objects.is_empty());
        assert!(
            net.places
                .iter()
                .all(|p| p.reference.is_none() && p.object.is_none())
        );
        assert_eq!(net.places.len(), model.places.len() - 1);
        assert_eq!(net.arcs.len(), model.arcs.len());
        // The producer's and the consumer's arcs meet at the one place.
        let shared = model.resolve(petri_core::PlaceId(0));
        assert_eq!(net.arcs.iter().filter(|a| a.place == shared).count(), 2);
    }

    #[test]
    fn the_model_shows_links_between_objects() {
        let svg = |frames| {
            in_frame(|ctx| {
                let mut app = App::default();
                app.net = net();
                app.picture(ctx, "", None, true, frames).unwrap()
            })
            .svg(None)
        };
        // A dashed link line: many short segments.
        assert!(svg(true).matches("<line").count() > svg(false).matches("<line").count() + 3);
    }

    #[test]
    fn file_names_lose_characters_windows_refuses() {
        assert_eq!(
            file_name(&["bank", "Cashier: 1"], "svg"),
            "bank - Cashier_ 1.svg"
        );
        assert_eq!(file_name(&["bank", ""], "png"), "bank.png");
        assert_eq!(file_name(&["", ""], "png"), "net.png");
    }

    #[test]
    fn the_picture_of_the_net_has_the_bends_of_its_view() {
        let mut net = petri_core::Net::new("bends");
        let p = net.add_place("P", 1);
        let t = net.add_transition("T", 0);
        net.add_input(p, t, 1, "standard");
        net.arcs[0].bends.net = Some(vec![[-50.0, 40.0]]);
        assert!(fused(&net).arcs[0].bends.objects.is_empty());
        net.view = petri_core::View::Net;
        assert_eq!(fused(&net).arcs[0].bends.objects, [[-50.0, 40.0]]);
    }
}
