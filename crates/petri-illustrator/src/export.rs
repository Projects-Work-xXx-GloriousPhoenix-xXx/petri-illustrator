//! Pictures of the net as SVG and PNG files.
//!
//! A picture is drawn by the same code as the canvas, onto a layer of its own; the shapes it
//! leaves there are written as SVG. A PNG is that SVG rasterized.

mod cards;
mod files;
mod svg;
mod window;

#[cfg(test)]
mod tests;

use eframe::egui;
use eframe::egui::{Color32, Pos2, Rect, Shape, Vec2};

pub(crate) use files::{Settings, file_name, fused, layout, write};
pub(crate) use window::Job;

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
}
