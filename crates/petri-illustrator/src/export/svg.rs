//! A picture as SVG and PNG.

use super::{Anchor, Picture, Text};
use crate::i18n::{Language, fonts};
use eframe::egui;
use eframe::egui::{Color32, Pos2, Shape, Stroke, StrokeKind};
use eframe::epaint::{ColorMode, TextShape};
use resvg::usvg::fontdb::Database;
use std::sync::{Arc, OnceLock};

impl Picture {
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
        let pixmap = self.pixels(background, scale)?;
        pixmap.encode_png().map_err(|e| e.to_string())
    }

    /// The same as an image to show in the window.
    pub(crate) fn image(
        &self,
        background: Option<Color32>,
        scale: f32,
    ) -> Result<egui::ColorImage, String> {
        let pixmap = self.pixels(background, scale)?;
        let size = [pixmap.width() as usize, pixmap.height() as usize];
        Ok(egui::ColorImage::from_rgba_premultiplied(
            size,
            pixmap.data(),
        ))
    }

    fn pixels(
        &self,
        background: Option<Color32>,
        scale: f32,
    ) -> Result<resvg::tiny_skia::Pixmap, String> {
        let svg = self.svg(background);
        // Only Japanese has kana.
        let kana = svg.chars().any(|c| matches!(c, '\u{3041}'..='\u{30ff}'));
        let asian = if kana {
            Language::Japanese
        } else {
            Language::Chinese
        };
        let fonts = resvg::usvg::FontdbResolver::new(move || egui_fonts(asian));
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
        Ok(pixmap)
    }
}

/// The fonts egui draws with, so that a PNG looks like the canvas, and those of the system
/// (DejaVu Sans of the figures, if it is there). A character they lack is looked for in the order
/// of the fonts, so those for `asian` characters, Japanese or Chinese, come first.
/// Loaded once: the system has hundreds.
fn egui_fonts(asian: Language) -> Arc<Database> {
    static FONTS: OnceLock<[Arc<Database>; 2]> = OnceLock::new();
    let [japanese, chinese] = FONTS.get_or_init(|| {
        let mut all = Database::new();
        all.load_system_fonts();
        for data in egui::FontDefinitions::default().font_data.values() {
            all.load_font_data(data.font.as_ref().as_ref().to_vec());
        }
        [Language::Japanese, Language::Chinese].map(|language| {
            let mut db = Database::new();
            let first = fonts::face(&all, language);
            for face in (first.and_then(|id| all.face(id)).into_iter())
                .chain(all.faces().filter(|f| Some(f.id) != first))
            {
                db.push_face_info(face.clone());
            }
            db.set_sans_serif_family("Ubuntu");
            Arc::new(db)
        })
    });
    if asian == Language::Japanese {
        japanese.clone()
    } else {
        chinese.clone()
    }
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

pub(super) fn points(points: &[Pos2]) -> String {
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

/// Each row of the text at its baseline, in the size and colour it was laid out with. It is held
/// by its middle: a viewer's font is seldom as wide as the one measured here, and a number has to
/// stay in the middle of its circle.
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
    let turned = if text.angle == 0.0 {
        String::new()
    } else {
        let (degrees, at) = (text.angle.to_degrees(), text.pos);
        format!(
            " transform=\"rotate({degrees:.2} {:.2} {:.2})\"",
            at.x, at.y
        )
    };
    for placed in &text.galley.rows {
        let (Some(first), Some(last)) = (placed.row.glyphs.first(), placed.row.glyphs.last())
        else {
            continue;
        };
        let line: String = placed.row.glyphs.iter().map(|g| g.chr).collect();
        let at = text.pos + placed.pos.to_vec2() + first.pos.to_vec2();
        let half = (last.pos.x + last.advance_width - first.pos.x) / 2.0;
        out.push_str(&format!(
            "<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{size}\" font-weight=\"{}\"{} \
             text-anchor=\"middle\" xml:space=\"preserve\"{turned}>{}</text>\n",
            at.x + half,
            at.y,
            if light { "300" } else { "normal" },
            paint("fill", color),
            escape(&line)
        ));
    }
}
