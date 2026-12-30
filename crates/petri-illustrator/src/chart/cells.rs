//! A map: a value over two others, as cells of a colour.

use super::view::fine;
use super::{Chart, Colouring, Look, Plot, within};
use crate::i18n::tr;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rangef, Rect, Stroke, StrokeKind, Vec2,
};
use eframe::epaint::TextShape;

/// A value over the piece of the two others around a point; later cells cover earlier ones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cell {
    pub(crate) at: [f64; 2],
    /// Half its width and height.
    pub(crate) half: [f64; 2],
    pub(crate) value: f64,
    pub(crate) error: f64,
    /// The one looked for.
    pub(crate) best: bool,
}

impl Cell {
    fn rect(&self, plot: &Plot) -> Rect {
        let corner =
            |k: f64| plot.at([self.at[0] + k * self.half[0], self.at[1] + k * self.half[1]]);
        // What of it is in the part shown.
        Rect::from_two_pos(corner(-1.0), corner(1.0)).intersect(plot.area)
    }
}

/// Black or white, whichever is read better on `color`.
fn ink_on(color: Color32) -> Color32 {
    let [r, g, b, _] = color.to_array().map(f32::from);
    if 0.299 * r + 0.587 * g + 0.114 * b > 140.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

impl Chart {
    /// The least and the greatest of the values of the cells that are seen.
    pub(crate) fn extent(&self) -> [f64; 2] {
        (self.seen().into_iter()).fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], c| {
            [a.min(c.value), b.max(c.value)]
        })
    }

    pub(super) fn draw_cells(&self, painter: &Painter, plot: &Plot, look: &Look) {
        let [least, most] = self.extent();
        let colouring = Colouring::chosen();
        let by = |value: f64| {
            if colouring.logarithm && least > 0.0 {
                value.ln()
            } else {
                value
            }
        };
        // In a part of the map the values are near one another.
        let step = self.view.map_or(f64::INFINITY, |_| (most - least) / 50.0);
        for cell in &self.cells {
            let rect = cell.rect(plot);
            if !rect.is_positive() {
                continue;
            }
            let part = if most > least {
                (by(cell.value) - by(least)) / (by(most) - by(least))
            } else {
                0.5
            };
            let color = colouring.palette.at(look.dark, part);
            painter.rect_filled(rect, 0.0, color);
            let gap = Stroke::new(1.0, look.surface);
            painter.rect_stroke(rect, 0.0, gap, StrokeKind::Inside);
            // Whether what covers it later leaves room for its text.
            let covered = (self.cells.iter())
                .any(|c| c.half[0] < cell.half[0] && c.rect(plot).shrink(1.0).intersects(rect));
            if rect.width() > 44.0 && rect.height() > 16.0 && !covered {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    fine(cell.value, step),
                    FontId::proportional(11.0),
                    ink_on(color),
                );
            }
        }
        for cell in self.cells.iter().filter(|c| c.best) {
            let rect = cell.rect(plot);
            if !rect.is_positive() {
                continue;
            }
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(4.0, look.surface),
                StrokeKind::Middle,
            );
            // Orange is not seen on every palette, the ink is.
            painter.rect_stroke(rect, 0.0, Stroke::new(2.0, look.ink), StrokeKind::Middle);
        }
    }

    /// What the colours mean, from `at` on, in one line; returns where it ends.
    pub(super) fn draw_scale(&self, painter: &Painter, at: Pos2, look: &Look) {
        const PIECES: u8 = 24;
        const PIECE: Vec2 = Vec2::new(5.0, 9.0);
        let [least, most] = self.extent();
        let step = self.view.map_or(f64::INFINITY, |_| (most - least) / 50.0);
        let font = FontId::proportional(12.0);
        let write = |at: Pos2, value: f64| {
            let text = fine(value, step);
            painter.text(at, Align2::LEFT_CENTER, text, font.clone(), look.weak)
        };
        let colouring = Colouring::chosen();
        let mut left = write(at, least).right() + 6.0;
        for k in 0..PIECES {
            let corner = Pos2::new(left, at.y - PIECE.y / 2.0);
            // A little wider, not to leave gaps.
            let rect = Rect::from_min_size(corner, PIECE + Vec2::new(0.5, 0.0));
            let color = colouring
                .palette
                .at(look.dark, f64::from(k) / f64::from(PIECES - 1));
            painter.rect_filled(rect, 0.0, color);
            left += PIECE.x;
        }
        let end = write(Pos2::new(left + 6.0, at.y), most).right();
        if colouring.logarithm && least > 0.0 {
            let at = Pos2::new(end + 6.0, at.y);
            painter.text(at, Align2::LEFT_CENTER, "(log)", font, look.weak);
        }
    }

    /// How wide the place of the name along the left axis is: that of a map only, as the title
    /// over it says what the colours are.
    pub(super) fn name_room(&self) -> f32 {
        if self.cells.is_empty() { 0.0 } else { 20.0 }
    }

    /// The name of the left axis along its middle, read upwards, and cut if it is longer.
    pub(super) fn draw_upright_name(
        &self,
        painter: &Painter,
        left: f32,
        along: Rangef,
        look: &Look,
    ) {
        let font = FontId::proportional(12.0);
        let mut job = LayoutJob::simple_singleline(self.y_name.clone(), font, look.ink);
        job.wrap = TextWrapping::truncate_at_width(along.span());
        let galley = painter.layout_job(job);
        let middle = Pos2::new(left + galley.size().y / 2.0, along.center());
        painter.add(
            TextShape::new(middle - galley.size() / 2.0, galley, look.ink)
                .with_angle_and_anchor(-std::f32::consts::FRAC_PI_2, Align2::CENTER_CENTER),
        );
    }

    /// A dashed line around or through the point whose distribution is shown.
    pub(super) fn draw_picked(&self, painter: &Painter, plot: &Plot, look: &Look) {
        let Some(at) = self.picked else {
            return;
        };
        let path = if self.cells.is_empty() {
            let x = plot.at([at[0], plot.y[0]]).x;
            vec![
                Pos2::new(x, plot.area.top()),
                Pos2::new(x, plot.area.bottom()),
            ]
        } else {
            // The finest one there is over the others.
            let Some(cell) = self.cells.iter().rev().find(|c| c.at == at) else {
                return;
            };
            let r = cell.rect(plot).shrink(2.0);
            if !r.is_positive() {
                return;
            }
            let corners = [r.left_top(), r.right_top(), r.right_bottom()];
            let path = [&corners[..], &[r.left_bottom(), r.left_top()]].concat();
            painter.add(egui::Shape::line(
                path.clone(),
                Stroke::new(2.0, look.surface),
            ));
            path
        };
        let line = Stroke::new(2.0, look.ink);
        painter.extend(egui::Shape::dashed_line(&path, line, 5.0, 4.0));
    }

    /// What a click does, under the values told.
    pub(super) fn pick_hint(&self, ui: &mut egui::Ui) {
        if self.picks {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            ui.label(egui::RichText::new(tr("Click: the distribution")).weak());
        }
    }

    /// Tells of the cell under the pointer; the point it is of.
    pub(super) fn cell_told(
        &self,
        ui: &egui::Ui,
        response: &egui::Response,
        plot: &Plot,
        pointer: Pos2,
        look: &Look,
    ) -> Option<[f64; 2]> {
        let under = |c: &&Cell| c.rect(plot).contains(pointer);
        let cell = self.cells.iter().rev().find(under)?;
        let line = Stroke::new(1.5, look.ink);
        ui.painter()
            .rect_stroke(cell.rect(plot), 0.0, line, StrokeKind::Inside);
        let of = [&self.x_name, &self.y_name];
        response.clone().on_hover_ui_at_pointer(|ui| {
            for (name, value) in of.into_iter().zip(cell.at) {
                ui.label(format!("{name} = {value}"));
            }
            ui.strong(within(cell.value, cell.error));
            self.pick_hint(ui);
            ui.label(egui::RichText::new(tr("Wheel: zoom, drag: move")).weak());
        });
        Some(cell.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_has_its_values_and_marks_the_best() {
        let cell = |x: f64, y: f64, best| Cell {
            at: [x, y],
            half: [0.5, 0.5],
            value: x * 10.0 + y,
            error: 0.1,
            best,
        };
        let chart = Chart {
            title: "Queue".into(),
            x_name: "servers".into(),
            y_name: "load".into(),
            cells: vec![
                cell(1.0, 1.0, true),
                cell(2.0, 1.0, false),
                cell(1.0, 2.0, false),
            ],
            ..Chart::default()
        };
        let mut svg = String::new();
        let mut out = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            let picture = chart.picture(ui.ctx(), "c").expect("something is drawn");
            svg = picture.svg(Some(Color32::WHITE));
        });
        out.textures_delta.clear();
        // The name of the left axis is read upwards.
        let load = svg.lines().find(|l| l.ends_with(">load</text>")).unwrap();
        assert!(load.contains("transform=\"rotate(-90.00 "), "{load}");
        assert_eq!(svg.matches("rotate(").count(), 1);
        for text in [">Queue<", ">servers<", ">11<", ">21<", ">12<"] {
            assert!(svg.contains(text), "{text} in {svg}");
        }
        assert_eq!(ink_on(Color32::from_rgb(196, 224, 255)), Color32::BLACK);
        assert_eq!(ink_on(Color32::from_rgb(20, 48, 79)), Color32::WHITE);
    }
}
